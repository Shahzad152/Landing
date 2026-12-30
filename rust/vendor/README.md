`compose`, `motion` and `shapes` come from Smooth 0.4.1 (https://github.com/fursonek/smooth, commit 11af355), used
under the MIT licence in each folder. Three changes: `Painter::raw` is public, and `Painter::line`
and `Painter::shape` are new.

The rest of Smooth (`core`, `platform`, `shell`) is GPL-3.0: never copy from it into Nimbus.

`../patch/windows-link` is our own stand-in for Microsoft's crate of that name; its first lines say why.
