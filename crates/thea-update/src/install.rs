//! Installing the downloaded packages: PackageKit over D-Bus first (the
//! system's own installer, which asks for the password through the
//! desktop), `pkexec apt-get` on a computer without it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib::prelude::ToVariant;
use gtk4::glib::{self, Variant};

const PK: &str = "org.freedesktop.PackageKit";
const PK_PATH: &str = "/org/freedesktop/PackageKit";
const TRANSACTION: &str = "org.freedesktop.PackageKit.Transaction";
/// PackageKit's exit code for a transaction that worked.
const EXIT_SUCCESS: u32 = 1;
/// And for one canceled.
const EXIT_CANCELLED: u32 = 3;

/// Why an install didn't happen.
#[derive(Debug)]
pub(crate) enum Failure {
    /// Neither PackageKit nor pkexec is on this computer.
    NoInstaller,
    /// PackageKit isn't; pkexec may be.
    NoPackageKit,
    /// Someone said no, or canceled the password prompt.
    Refused(String),
    Failed(String),
}

/// What PackageKit has said so far about a transaction.
#[derive(Debug, Default)]
struct Heard {
    percent: Option<u32>,
    error: Option<String>,
    finished: Option<u32>,
}

/// Installs `paths` with PackageKit, telling `progress` how far along it
/// is (0 to 1, `None` while it can't say).
pub(crate) async fn packagekit(paths: &[PathBuf], progress: impl Fn(Option<f64>)) -> Result<(), Failure> {
    let failed = |e: glib::Error| Failure::Failed(e.message().to_string());
    let bus = gio::bus_get_future(gio::BusType::System).await.map_err(failed)?;
    let made = bus
        .call_future(
            Some(PK),
            PK_PATH,
            PK,
            "CreateTransaction",
            None,
            Some(glib::VariantTy::new("(o)").map_err(|e| Failure::Failed(e.to_string()))?),
            gio::DBusCallFlags::NONE,
            30_000,
        )
        .await;
    let made = match made {
        Ok(v) => v,
        Err(e)
            if e.matches(gio::DBusError::ServiceUnknown)
                || e.matches(gio::DBusError::NameHasNoOwner)
                || e.matches(gio::DBusError::SpawnServiceNotFound) =>
        {
            return Err(Failure::NoPackageKit);
        }
        Err(e) => return Err(failed(e)),
    };
    let path = made
        .child_value(0)
        .str()
        .map(str::to_string)
        .ok_or_else(|| Failure::Failed("PackageKit gave no transaction".into()))?;

    let heard = Rc::new(RefCell::new(Heard::default()));
    let _listening = {
        let heard = heard.clone();
        bus.subscribe_to_signal(
            Some(PK),
            None,
            None,
            Some(&path),
            None,
            gio::DBusSignalFlags::NONE,
            move |s| {
                let mut h = heard.borrow_mut();
                match (s.interface_name, s.signal_name) {
                    (TRANSACTION, "ErrorCode") => {
                        let details = s
                            .parameters
                            .try_child_value(1)
                            .and_then(|d| d.str().map(str::to_string));
                        h.error = Some(details.unwrap_or_else(|| "PackageKit gave no reason".into()));
                    }
                    (TRANSACTION, "Finished") => {
                        h.finished = Some(s.parameters.try_child_value(0).and_then(|e| e.get()).unwrap_or(0));
                    }
                    ("org.freedesktop.DBus.Properties", "PropertiesChanged") => {
                        if let Some(p) = s
                            .parameters
                            .try_child_value(1)
                            .and_then(|d| glib::VariantDict::new(Some(&d)).lookup_value("Percentage", None))
                            .and_then(|p| p.get::<u32>())
                        {
                            h.percent = (p <= 100).then_some(p);
                        }
                    }
                    _ => {}
                }
            },
        )
    };
    let call = |method: &str, args: Variant| {
        bus.call_future(
            Some(PK),
            &path,
            TRANSACTION,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
            // The password prompt may be open a long while.
            i32::MAX,
        )
    };
    // Without "interactive", PackageKit won't ask for the password.
    call("SetHints", (vec!["interactive=true".to_string()],).to_variant())
        .await
        .map_err(failed)?;
    let files: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    // Flags 0: not "only trusted", since these files are checked by their
    // checksum rather than a signature; PackageKit asks for the password.
    if let Err(e) = call("InstallFiles", (0u64, files).to_variant()).await {
        return Err(
            if e.matches(gio::DBusError::AccessDenied) || e.message().contains("Refused") {
                Failure::Refused(e.message().to_string())
            } else {
                failed(e)
            },
        );
    }
    loop {
        let (percent, finished) = {
            let h = heard.borrow();
            (h.percent, h.finished)
        };
        progress(percent.map(|p| f64::from(p) / 100.0));
        if let Some(exit) = finished {
            let error = heard.borrow_mut().error.take();
            return match (exit, error) {
                (EXIT_SUCCESS, _) => Ok(()),
                (EXIT_CANCELLED, _) => Err(Failure::Refused("The update was canceled.".into())),
                (_, Some(e)) if e.contains("authoriz") || e.contains("authenticat") => {
                    Err(Failure::Refused(e))
                }
                (_, Some(e)) => Err(Failure::Failed(e)),
                (_, None) => Err(Failure::Failed("PackageKit stopped without saying why".into())),
            };
        }
        glib::timeout_future(Duration::from_millis(150)).await;
    }
}

/// Installs `paths` with `pkexec apt-get`, which asks for the password.
/// Blocks until it's done.
pub(crate) fn pkexec(paths: &[PathBuf]) -> Result<(), Failure> {
    let out = std::process::Command::new("pkexec")
        .args([
            "/usr/bin/env",
            "DEBIAN_FRONTEND=noninteractive",
            "/usr/bin/apt-get",
            "install",
            "-y",
        ])
        .args(paths)
        .output();
    match out {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Failure::NoInstaller),
        Err(e) => Err(Failure::Failed(e.to_string())),
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let said = String::from_utf8_lossy(&o.stderr);
            let last: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
            let last = last[last.len().saturating_sub(4)..].join("\n");
            match o.status.code() {
                Some(126) => Err(Failure::Refused("The password prompt was closed.".into())),
                Some(127) => Err(Failure::Refused(if last.is_empty() {
                    "This computer didn't allow it.".into()
                } else {
                    last
                })),
                _ => Err(Failure::Failed(last)),
            }
        }
    }
}
