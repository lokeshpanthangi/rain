# Connector logos

Real company logos for the Connections page and the day brief, in each
company's own colours. They are the only place in the phone apps where blue
or violet may appear (Nani, Dec 14: "Yes, logos only"); the test
`no_blue_or_violet_in_the_phone_apps` in `crates/rain-gateway/tests/routes.rs`
allows those colours in the generated logo files and nowhere else.

`python3 scripts/logos.py` turns these SVGs into:

- Android vector drawables: `apps/android/app/src/main/res/drawable/logo_<name>.xml`
- iPhone vector images: `apps/ios/RAIN/Assets.xcassets/Logos/logo-<name>.imageset/`

Nothing is fetched at run time.

## Where each file comes from

| File | Source | Licence of the file |
| --- | --- | --- |
| gmail.svg | gilbarbara/logos, google-gmail | CC0 1.0 |
| google-calendar.svg | gilbarbara/logos, google-calendar | CC0 1.0 |
| notion.svg | gilbarbara/logos, notion-icon | CC0 1.0 |
| linear.svg | gilbarbara/logos, linear-icon | CC0 1.0 |
| todoist.svg | gilbarbara/logos, todoist-icon | CC0 1.0 |
| github.svg | gilbarbara/logos, github-icon | CC0 1.0 |
| zapier.svg | simple-icons, zapier, with Zapier's orange #FF4F00 | CC0 1.0 |
| outlook.svg | vscode-icons, file_type_outlook | MIT |

## Using the marks

The file licences cover the drawings. The marks themselves are the companies'
trademarks, and RAIN uses them only the way their brand pages allow for
integrations: to show that RAIN connects to that service.

- Show each logo whole, in its own colours, not stretched, recoloured,
  cropped or animated.
- Keep it next to the service's name, on a plain tile, never as RAIN's own
  mark or bigger than RAIN's.
- Don't suggest the company made, sponsors or endorses RAIN.
- Google's Gmail and Calendar marks have their own rules for apps that use
  Google sign-in; check the Google brand terms again before a store listing.
