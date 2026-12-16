# Cloud Nine BBS: the image prompts

The pictures for the Cloud Nine demo board, made with Flux in ComfyUI. The look: a bright
cloud-filled sky, torn white paper, and the glossy "Frutiger Aero" finish of the late 2000s
(glass, water drops, bubbles, grass green and sky blue, soft lens flares), with the bold,
busy cheer of a mid-90s BBS.

Save each picture into `demo/cloud-nine/raw/` under the file name given (PNG is fine for all
of them). That folder isn't published; the demo's build step crops, resizes and cuts them out
into the board's screens.

## Settings that suit these

- About 25–30 steps, guidance around 3.5 (lower, 2.5–3, for the photos and wallpapers).
- Sizes are given for each group. Flux works best near one megapixel in multiples of 64, so
  wide pictures are asked for at **1920 × 1088** and trimmed to 1080 afterwards.
- **Cut-outs** (icons, paper, the mascot): if you have a background-removal node (ComfyUI-RMBG
  or BiRefNet), save those as PNG with a transparent background. If not, leave them on the plain
  white background the prompt asks for, and the build step cuts them out.
- Make two or three of each and keep the best; consistency matters more than any single one.

Every prompt ends with the **style line**:

> *Frutiger Aero style, glossy, clean, bright saturated sky blue and fresh green, soft studio
> lighting, high detail, 2007 desktop aesthetic*

(Paste it after each prompt below where it says **+ style**.)

## 1. Backgrounds (1920 × 1088)

| File | Prompt |
|---|---|
| `bg-sky.png` | A wide bright blue sky full of big fluffy white cumulus clouds, a soft warm sun glow in the upper left with a gentle lens flare, the sky deepening to rich blue at the top, no ground, no text. + style |
| `bg-sky-soft.png` | A calm pale blue sky with thin soft white clouds, very even and gentle, low contrast so text on top stays easy to read, no sun, no text. + style |
| `bg-welcome.png` | A heavenly scene above the clouds: a sea of puffy white clouds under a brilliant blue sky, sunbeams from behind; floating in the center, big glossy 3D lettering reading "CLOUD NINE" in aqua blue glass with white highlights and a soft reflection, resting on a small fluffy cloud, with tiny glass bubbles around it. Leave the lower third fairly calm. + style |
| `bg-meadow.png` | Rolling bright green grassy hills under a blue sky with white clouds, a few water droplets catching the light in the foreground, no buildings, no text. + style |
| `bg-water.png` | A clear turquoise lake surface seen just above the water line, sunlit ripples, bubbles rising, blue sky and clouds above, no text. + style |
| `bg-night.png` | A deep blue twilight sky with glowing clouds lit pink and gold by the last of the sun, a few early stars, no text. + style |

## 2. Torn paper (cut-outs, on a plain white background)

These become the panels the menus and lists sit on. Ask for them flat, straight on, with a soft shadow.

| File | Size | Prompt |
|---|---|---|
| `paper-wide.png` | 1920 × 1088 | A single sheet of bright white paper seen straight on, wider than tall, all four edges roughly torn with fibrous ragged edges, a soft drop shadow, laid on a plain light gray background, nothing written on it. |
| `paper-tall.png` | 1088 × 1920 | The same torn white paper sheet, taller than wide, ragged torn edges, soft drop shadow, plain light gray background, blank. |
| `paper-strip.png` | 1920 × 512 | A long narrow strip of white paper torn off a sheet, ragged torn edges top and bottom, soft drop shadow, plain light gray background, blank. |
| `paper-note.png` | 1024 × 1024 | A small square sticky note of pale yellow paper with one torn edge and a curled corner, soft shadow, plain light gray background, blank. |

## 3. Icons (1024 × 1024 each; cut-outs, on a plain white background)

One glossy object per picture, centered, filling about two thirds of the frame, slight three-quarter view, soft reflection under it. Each prompt: **"A glossy 3D icon of …, centered on a plain white background, no text." + style**

| File | … of |
|---|---|
| `icon-files.png` | a blue glass folder with a few white papers sticking out |
| `icon-forums.png` | two overlapping speech bubbles, one aqua blue and one lime green, glass |
| `icon-mail.png` | a white envelope with a blue glass wax seal and a small swoosh |
| `icon-chat.png` | three small round glass bubbles in a row, aqua, green and sky blue, like a conversation |
| `icon-music.png` | a shiny blue music note with water droplets and a few bubbles |
| `icon-pictures.png` | a glossy instant photo of a sunny meadow, slightly tilted |
| `icon-games.png` | a rounded glossy white game controller with blue buttons |
| `icon-trivia.png` | a golden trophy cup with a blue glass question mark on it |
| `icon-poll.png` | a glass ballot box with a green check mark |
| `icon-news.png` | a rolled-up newspaper tied with a blue ribbon |
| `icon-people.png` | three small glossy figures, blue, green and aqua, standing together |
| `icon-search.png` | a silver magnifying glass with a sky blue lens |
| `icon-settings.png` | a polished silver gear with a blue glass center |
| `icon-documents.png` | a neat stack of white pages with a blue paper clip |
| `icon-signout.png` | a glossy blue door slightly open with warm light inside |
| `icon-transfers.png` | two glass arrows, one green pointing down and one blue pointing up |
| `icon-help.png` | a glossy blue round button with a white question mark |
| `icon-globe.png` | a shiny blue and green glass Earth globe with a white orbit swoosh |

## 4. The mascot (cut-out, 1024 × 1024, white background)

| File | Prompt |
|---|---|
| `mascot.png` | A cute round smiling cloud character with small arms, big friendly eyes, a tiny aqua glass halo, glossy 3D render, waving hello, centered on a plain white background, no text. + style |
| `mascot-wave.png` | The same cute cloud character holding a small sign, cheerful, glossy 3D render, plain white background, the sign blank. + style |

## 5. Member pictures (1024 × 1024; 30 of them)

Friendly 3D cartoon avatars in a glossy Aero style rather than real-looking people. Each prompt:
**"A glossy 3D cartoon avatar portrait of …, head and shoulders, soft sky blue gradient background, friendly expression, no text." + style**

Save as `avatar-01.png` to `avatar-30.png`, in this order:

1. a red fox wearing big headphones
2. an owl with round glasses
3. a smiling young woman with curly red hair and a green scarf
4. a penguin in a tiny knitted hat
5. an older man with a white beard and a fishing cap
6. a cat with a bow tie
7. a young man with a blue beanie and freckles
8. a panda holding a cup of tea
9. a woman with short silver hair and big earrings
10. a raccoon with aviator goggles
11. a teenager with braces and a baseball cap
12. a golden retriever with a red bandana
13. a woman with long black hair and a yellow raincoat
14. a frog wearing a straw hat
15. a man with a curly mustache and a bowler hat
16. a hedgehog with a tiny backpack
17. a grandmother with pearl glasses and a knitted cardigan
18. a robot with a friendly round screen face
19. a girl with pigtails and a paper airplane
20. a koala typing on a plain silver laptop with no logo
21. a man with dreadlocks and a green hoodie
22. a parrot with a pirate hat
23. a woman astronaut with a bubble helmet
24. a bunny with sunglasses
25. a chef with a tall white hat
26. a sloth hugging a pillow
27. a punk with a blue mohawk and a friendly grin
28. a turtle with a tiny surfboard
29. a wizard with a starry blue hat
30. a cheerful snowman with a scarf

## 6. Pictures for the libraries (1920 × 1088; 24 of them)

Wallpapers and photos for the picture library: bright, glossy, period. Save as `pic-01.png` to `pic-24.png`.
Each prompt **+ style**, except the four marked *photo*, which instead end with "*sharp natural photograph, daylight*":

1. water droplets on a bright green leaf, macro
2. a school of orange goldfish in clear blue water
3. a dolphin leaping out of a turquoise sea at sunset
4. glossy soap bubbles floating over a green meadow
5. a lone tree on a grassy hill under a huge blue sky
6. an aurora over a snowy mountain lake
7. a glass sphere reflecting a sunny beach
8. a hot air balloon drifting through cotton clouds
9. a waterfall in a lush green rainforest
10. a lighthouse on a cliff with crashing waves (*photo*)
11. tulip fields in rows of red, yellow and pink (*photo*)
12. a city skyline of glass towers at dusk with glowing windows
13. a koi pond with lily pads from above
14. a sailboat on a calm blue bay (*photo*)
15. abstract flowing aqua and green light ribbons on deep blue
16. a sunflower close up against a blue sky
17. a butterfly with iridescent blue wings on a flower
18. a snowy pine forest under a clear blue sky
19. a jellyfish glowing in deep blue water
20. a rainbow over green hills after rain
21. a red vintage car parked by the sea (*photo*)
22. a cozy treehouse in a big green tree
23. planets and glowing nebula in deep space, glossy
24. a paper airplane flying through bright clouds

## 7. Album covers (1024 × 1024; 8 of them)

For the made-up bands whose (synthesized) songs fill the music library. Save as `cover-1.png` to `cover-8.png`.
Each prompt: **"An album cover for the band "<band>" called "<album>": <scene>, with the band name and album title in clean modern lettering." + style**

| # | Band | Album | Scene |
|---|---|---|---|
| 1 | Aqua Lagoon | Glass Horizon | a glass sphere floating over a turquoise sea |
| 2 | The Cumulus Club | Sky High | four cartoon clouds wearing sunglasses |
| 3 | Bubbleworks | Fizz | bright bubbles bursting over green grass |
| 4 | Neon Meadow | Daydream Static | a meadow at dusk with glowing fireflies |
| 5 | Polar Pixel | Snow Mode | a pixel-art penguin on an iceberg |
| 6 | Dial-Up Dreams | 56K | a beige 1990s external dial-up modem, a low flat rectangular plastic box seen from the front at an angle, a row of small glowing green and red status lights along its front edge, a coiled telephone cord, neon light streaks flowing out of it like data |
| 7 | Lakeside Radio | Ripples | ripples spreading on a still blue lake |
| 8 | Silver Lining | After the Rain | sun breaking through storm clouds |

## Where to put them

Everything goes into `demo/cloud-nine/raw/`. Tell Claude when a group is done; it looks at
them, says if any need another try, and builds them into the board.
