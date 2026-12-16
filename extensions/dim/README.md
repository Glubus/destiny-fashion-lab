# D2FL for DIM

A small browser extension that adds a floating **D2FL** button (bottom-left) to
[Destiny Item Manager](https://app.destinyitemmanager.com). It opens a "Set fashion"
panel with looks from the [Destiny Fashion Lab](https://d2fl.prism.am) gallery. Click a
look and DIM opens its loadout drawer with that look's ornaments and shaders, without
changing your gear. You confirm or apply it there.

It works on `app.destinyitemmanager.com` and `beta.destinyitemmanager.com`. Press
Escape or the close button to hide the panel.

## Install

### Chrome / Chromium / Edge

1. Open `chrome://extensions` and enable Developer mode.
2. Choose **Load unpacked** and select this folder (`extensions/dim`).

### Firefox (temporary add-on)

Firefox needs the Firefox manifest. Either run `./package.sh` and load
`dist/firefox/manifest.json`, or copy `manifest.firefox.json` over `manifest.json`.
Then open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and
pick the manifest file. Firefox 128 or newer is required.

### Packaging

`./package.sh` builds `dist/chrome` and `dist/firefox` (each with the right
`manifest.json`) and zips them to `dist/d2fl-dim-chrome.zip` and
`dist/d2fl-dim-firefox.zip`.

## Configuration

The server address is the `ORIGIN` constant at the top of `content.js`
(default `https://d2fl.prism.am`).

## Privacy

No tracking, analytics or accounts. The extension only requests the D2FL public API
(`/api/outfits` and `/api/outfits/{code}/dim`) and the look preview images from
`https://d2fl.prism.am`. Nothing else is sent anywhere. The only thing stored is your
last class filter, in DIM's page `localStorage`. It reads nothing from DIM.
