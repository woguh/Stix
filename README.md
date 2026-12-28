<h1 align="center">
  <img src=".github/images/stix.png" width="880" alt="The Stix logo and name inside a screenshot selection. Press Print Screen, drag an area, copy it.">
</h1>

<p align="center">
  <a href="https://github.com/woguh/Stix/releases/latest/download/Stix-Setup.exe"><strong>Download Stix for Windows</strong></a>
  &nbsp;&nbsp;&nbsp; <a href="CHANGELOG.md">What's new</a>
</p>

Stix waits in the tray until you press <kbd>Print Screen</kbd>. Drag an area and copy, save, print or pin it, with arrows, boxes, a marker and text to point things out.

## Fast

This is how long each app takes to react after you press the key.

<img src=".github/images/speed.png" width="880" alt="Time until the screen starts to darken: Stix 30 ms, Lightshot 116 ms, Snipping Tool 280 ms.">

It stays out of the way the rest of the time:

| | Stix | Lightshot |
|---|--:|--:|
| Memory while it waits | 1.5 MB | 5.6 MB |
| Processor work per screenshot | 31 ms | 119 ms |
| Size on disk | 0.27 MB | 5.5 MB |

<sub>Median times on a Ryzen 7 9800X3D with two 1440p screens, Windows 11, December 2026. Lightshot 5.5 and the Snipping Tool that comes with Windows. Your times will differ.</sub>

## No telemetry

Stix doesn't collect anything. There is no account, and your screenshots stay on your PC unless you share them yourself.

It goes online by itself for one thing: once a week it asks GitHub whether there is a new version. GitHub sees your IP address when it does, as any website would. You can turn this off in Options. It downloads an update only when you choose **Install**.

## Install

1. Download [Stix-Setup.exe](https://github.com/woguh/Stix/releases/latest/download/Stix-Setup.exe) and open it.
2. If Windows says it protected your PC, choose **More info**, then **Run anyway**. It says so because Stix isn't signed.
3. Press <kbd>Print Screen</kbd>.

It installs for your account only, so you don't need an administrator. To remove it, go to **Installed apps** in Windows Settings.

Don't want to install anything? [Stix.exe](https://github.com/woguh/Stix/releases/latest/download/Stix.exe) is the same app and runs from any folder.

If another app already uses Print Screen, right-click Stix in the tray and pick other keys in **Options**.

## Updates

When a new version is out, Stix tells you. In **Options**, choose **Install** and Stix updates itself, restarts and keeps your settings. Nothing is downloaded until you do. **What's new** shows what changed.

To look right away, go to **Options** and choose **Check now**.

<details>
<summary><strong>Keyboard shortcuts</strong></summary>
<br>

| Press | To |
|---|---|
| <kbd>Enter</kbd> | Select the whole screen, or copy the selection |
| <kbd>Ctrl</kbd> + <kbd>C</kbd>, <kbd>S</kbd>, <kbd>P</kbd> or <kbd>T</kbd> | Copy, save, print, or pin to the screen |
| <kbd>P</kbd> <kbd>L</kbd> <kbd>A</kbd> <kbd>R</kbd> <kbd>M</kbd> <kbd>T</kbd> | Pen, line, arrow, rectangle, marker, text |
| Mouse wheel | Change the size of what you draw, or of the mark under the pointer |
| <kbd>Shift</kbd> while drawing | Keep lines straight and rectangles square |
| Arrow keys | Move the selection. <kbd>Ctrl</kbd> moves it faster, <kbd>Shift</kbd> resizes it |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd> or <kbd>Y</kbd> | Undo or redo |
| <kbd>Esc</kbd> | Close |

</details>

## License

[MIT](LICENSE)
