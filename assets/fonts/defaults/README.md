# pinax's default fonts

The fonts pinax carries with it, so that mathematics is set the same way on every device whatever
fonts the device has: STIX Two Math, which sets math, and STIX Integrals D, whose slimmer integral
signs the default profiles use in displays. They are written here so they can be read and used by
other programs; pinax reads its own copies, built into it, and rewrites this folder whenever it
differs from them, so a change made here does not last.

The text of a document, its headings, and its code are set in the fonts the device supplies, Times
New Roman, Helvetica Neue, and Monaco by default, each with others after it for a device that lacks
it. Those fonts are licensed with the system, so pinax does not carry them.

Fonts are found nearest first, a family in a nearer folder being taken over the same family further
out:

1. the project's `.pinax/fonts/`, which syncs with the project, for a font one document needs;
2. this device's `~/.config/pinax/fonts/`, beside this folder, for fonts every project on this
   device may use;
3. pinax's own, these;
4. the fonts installed on the device.

A font put in `~/.config/pinax/fonts/` stays on this device. One a project needs wherever it is
opened belongs in the project's `.pinax/fonts/`, when its license allows it to be copied there.

Both fonts are licensed under the SIL Open Font License 1.1: STIX Two Math under `OFL.txt`, STIX
Integrals D, from STIX 1.1, under `STIX-Font-License-2010.txt`.
