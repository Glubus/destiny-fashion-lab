# D2FL for DIM

A small browser extension that puts looks from the
[Destiny Fashion Lab](https://d2fl.prism.am) gallery into
[Destiny Item Manager](https://app.destinyitemmanager.com). Each look shows what you own
and what you lack. It works on `app.destinyitemmanager.com` and
`beta.destinyitemmanager.com` (English interface).

Where it adds **Set from D2FL**:

- **Next to "Choose fashion"** in a loadout's editor: fills the shaders and ornaments of
  the loadout being edited, by clicking through DIM's own fashion editor. Save the loadout
  to keep it.
- **On each saved loadout** of the Loadouts page: sets its fashion through DIM Sync,
  changing nothing else in the loadout.
- **In the menu of an in-game loadout**: opens the look on D2FL, which saves it into that
  loadout through your Bungie account. **Open in D2FL** there opens the loadout in the
  D2FL editor.
- The floating button (bottom-left) makes a new DIM loadout from a look.

## Install

### Chrome / Chromium / Edge

1. Open `chrome://extensions` and enable Developer mode.
2. Choose **Load unpacked** and select this folder (`extensions/dim`).

### Firefox (temporary add-on)

Firefox needs the Firefox manifest. Either run `./package.sh` and load
`dist/firefox/manifest.json`, or copy `manifest.firefox.json` over `manifest.json`.
Then open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and
pick the manifest file. Firefox 128 or newer is required.

### Safari (macOS, Safari 16.4 or newer)

Safari only loads extensions wrapped in an app, so this needs a Mac with Xcode. Run
`./package.sh`, then on the Mac:

```sh
xcrun safari-web-extension-converter dist/safari --app-name "D2FL for DIM" --no-open
```

Open the generated Xcode project, run it, then enable the extension in Safari >
Settings > Extensions and allow it on `app.destinyitemmanager.com`. Distributing it
outside your own Mac needs an Apple developer account. This target has not been tested
on a real Safari.

### Packaging

`./package.sh` builds `dist/chrome`, `dist/firefox` and `dist/safari` (each with the
right `manifest.json`) and zips them to `dist/d2fl-dim-<browser>.zip`.

## Configuration

The server address is the `ORIGIN` constant at the top of `background.js`
(default `https://d2fl.prism.am`).

## Privacy

No tracking or analytics. The extension asks `https://d2fl.prism.am` for the gallery
(`/api/outfits`, `/api/outfits/{code}/dim`) and, with your D2FL session cookie, for what
you own (`/api/me/owned`). Look icons load from `https://www.bungie.net`.

For a saved loadout it calls DIM Sync (`api.destinyitemmanager.com`) from DIM's page as
you, with the sync session DIM keeps in its own `localStorage` and the API key DIM itself
sends. `main.js` takes that key from DIM's requests, so the extension holds no key, and
nothing from DIM is sent to D2FL. It only reads your loadouts and rewrites the fashion of
the one you chose. The only thing the extension stores is your last class filter, in
DIM's page `localStorage`.
