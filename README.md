<h1 align="center">
  <img src=".github/images/stix.png" width="880" alt="The Stix logo and name inside a screenshot selection. Press Print Screen, drag an area, copy it.">
</h1>

<p align="center">
  <a href="https://github.com/woguh/Stix/releases/latest/download/Stix-Setup.exe"><strong>Download Stix for Windows</strong></a>
  &nbsp;&nbsp;&nbsp; <a href="CHANGELOG.md">What's new</a>
</p>

Stix waits in the tray until you press <kbd>Print Screen</kbd>. Drag an area and copy, save, print or pin it, with arrows, boxes, a marker and text to point things out.

## Buttons to know

| Do this | To |
|---|---|
| **Click a window** | Select exactly that window, rounded corners included |
| Hold <kbd>Space</kbd> | Slide the selection while you are still drawing it |
| Hold <kbd>Shift</kbd> | Keep lines straight and rectangles square |
| Turn the **mouse wheel** | Make what you draw thicker or thinner |
| <kbd>B</kbd> | Cover something up in solid black |
| Hold <kbd>Ctrl</kbd> | Move a drawing while a tool is selected |
| <kbd>Enter</kbd> | Take the whole screen, or copy the selection |

[All shortcuts](#all-shortcuts) are at the end of the page.

## See how it works

<table>
<tr>
<td width="500"><img src=".github/images/window.gif" width="480" alt="The pointer moves over two windows. Each gets a purple outline, and a click selects the second one."></td>
<td><strong>Take a window</strong><br><br>Point at a window and it gets an outline. Click, and exactly that window is selected. Dragging works from anywhere, as always.</td>
</tr>
<tr>
<td><img src=".github/images/space.gif" width="480" alt="A selection is begun in the wrong place. With Space held it slides over the window, then grows to fit."></td>
<td><strong>Hold <kbd>Space</kbd> to slide</strong><br><br>Started in the wrong corner? Hold Space, slide the whole selection over, let go and carry on.</td>
</tr>
<tr>
<td><img src=".github/images/magnifier.gif" width="480" alt="As the pointer slows down near a window's corner, a magnifier shows the single pixels there."></td>
<td><strong>Slow down to zoom in</strong><br><br>A magnifier comes up when you slow down to line up an edge. The purple lines are where it will land.</td>
</tr>
<tr>
<td><img src=".github/images/redact.gif" width="480" alt="A card number and an address are covered with black boxes."></td>
<td><strong>Press <kbd>B</kbd> to redact</strong><br><br>Drag over anything private. The picture you copy or save holds only black there, so nobody can uncover it.</td>
</tr>
<tr>
<td><img src=".github/images/move.gif" width="480" alt="An arrow that points at the wrong bar is dragged to the right one."></td>
<td><strong>Move what you drew</strong><br><br>With no tool selected, drag any arrow, box or line to where it belongs. With a tool selected, hold <kbd>Ctrl</kbd>, or click the tool again to put it down.</td>
</tr>
</table>

## Fast

This is how long each app takes to react after you press the key.

<img src=".github/images/speed.png" width="880" alt="Time until the screen starts to darken: Stix 30 ms, Lightshot 116 ms, Snipping Tool 280 ms.">

It stays out of the way the rest of the time:

| | Stix | Lightshot |
|---|--:|--:|
| Memory while it waits | 1.5 MB | 5.6 MB |
| Processor work per screenshot | 31 ms | 119 ms |
| Size on disk | 0.25 MB | 5.5 MB |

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

## All shortcuts

| Press | To |
|---|---|
| <kbd>Enter</kbd> | Select the whole screen, or copy the selection |
| <kbd>Ctrl</kbd> + <kbd>C</kbd>, <kbd>S</kbd>, <kbd>P</kbd> or <kbd>T</kbd> | Copy, save, print, or pin to the screen |
| <kbd>P</kbd> <kbd>L</kbd> <kbd>A</kbd> <kbd>R</kbd> <kbd>M</kbd> <kbd>T</kbd> <kbd>B</kbd> | Pen, line, arrow, rectangle, marker, text, redact |
| Mouse wheel | Change the size of what you draw, or of the mark under the pointer |
| <kbd>Space</kbd> while selecting | Slide the selection |
| <kbd>Shift</kbd> while drawing | Keep lines straight and rectangles square |
| <kbd>Ctrl</kbd> while pointing at a drawing | Pick it up, even with a tool selected |
| Arrow keys | Move the selection, or the drawing you clicked. <kbd>Ctrl</kbd> moves it faster, <kbd>Shift</kbd> resizes the selection |
| <kbd>Delete</kbd> | Remove the drawing you clicked |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd> or <kbd>Y</kbd> | Undo or redo |
| <kbd>Esc</kbd> | Close |

## License

[MIT](LICENSE)
