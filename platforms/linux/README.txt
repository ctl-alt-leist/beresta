Beresta for Linux

Install for this user:

    ./install.sh

This puts beresta-app and the beresta command in ~/.local/bin, and adds
Beresta to the applications with its icon. Run it again to install a newer
version over an older one.

Beresta draws with the GPU through Vulkan, and needs these, which most
desktops already have:

    Debian, Ubuntu:  mesa-vulkan-drivers libxkbcommon-x11-0 libgtk-3-0
    Fedora:          mesa-vulkan-drivers libxkbcommon-x11 gtk3
    Arch:            vulkan-icd-loader (and your GPU's Vulkan driver) libxkbcommon-x11 gtk3

If the window will not draw, WGPU_BACKEND=gl beresta-app tries OpenGL
instead of Vulkan.

To sync in the background from login on:

    beresta sync --background on

The guide for writers and the reference documentation are at
https://github.com/ctl-alt-leist/beresta
