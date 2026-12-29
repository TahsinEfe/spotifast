# Windows widgets (preview)

Now Playing, Album Cover, Controls and Devices for the Windows 11 Widgets
Board. This is a separate program for trying the widgets out. It is not part
of Spotifast's build, installer or releases.

Windows starts it when the board shows one of its widgets. It asks an
installed, running Spotifast for the song over the channel
`spotifast now-playing` uses, and draws the answer as an Adaptive Card. A
portable copy of Spotifast has a channel of its own, so the widgets do not
find it.

Windows only lists widgets from an app with a package identity. `package/`
gives the program one while its files stay outside the package. The package is
not signed, so installing it needs Developer Mode, which should be turned off
again after use.

## Build and install

The program needs `Microsoft.Windows.Widgets.dll` from version 2.7.2 of the
[Microsoft.WindowsAppSDK.Widgets](https://www.nuget.org/packages/Microsoft.WindowsAppSDK.Widgets/2.7.2)
NuGet package, which is not kept here. Unpack it (it is a zip file), then on a
Mac:

    rustup target add x86_64-pc-windows-gnu
    packaging/windows/widget/build-on-mac.sh path/to/unpacked SpotifastWidgets

Copy `SpotifastWidgets` to a 64-bit Intel or AMD PC and run `install.cmd`.
Windows runs the widgets from that folder, so keep it until `remove.cmd` has
run. `report.cmd` collects what helps when a widget does not work.

There is no script for building on Windows yet.

`cargo test` in this folder checks the song, card and channel code on any
system. `src/bindings.rs` was generated with windows-bindgen 0.104 from the
package's `Microsoft.Windows.Widgets.winmd`.
