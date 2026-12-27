# beresta's default fonts

The fonts beresta carries with it, so that mathematics is set the same way on every device whatever
fonts the device has: New Computer Modern Math, which sets the math of beresta's own profiles, and
STIX Two Math and TeX Gyre Pagella Math, which set the math of the journals' profiles that ask for
them. It is written here so it
can be read and used by other programs; beresta reads its own copy, built into it, and rewrites this
folder whenever it differs from it, so a change made here does not last.

The text of a document, its headings, and its code are set in the fonts the device supplies, Times
New Roman, Helvetica Neue, and Monaco by default, each with others after it for a device that lacks
it. Those fonts are licensed with the system, so beresta does not carry them.

Fonts are found nearest first, a family in a nearer folder being taken over the same family further
out:

1. the project's `.beresta/fonts/`, which syncs with the project, for a font one document needs;
2. this device's `~/.config/beresta/fonts/`, beside this folder, for fonts every project on this
   device may use;
3. beresta's own, this one;
4. the fonts installed on the device.

A font put in `~/.config/beresta/fonts/` stays on this device. One a project needs wherever it is
opened belongs in the project's `.beresta/fonts/`, when its license allows it to be copied there.
beresta's documentation shows 21 free math fonts, set on a page each, in `docs/+figures/math-fonts.pdf`.

New Computer Modern Math is by Antonis Tsolomitis, after Donald Knuth's Computer Modern, and TeX
Gyre Pagella Math is by the GUST e-foundry, after Palatino; both are licensed under the GUST Font
License, in `GUST-FONT-LICENSE.txt`. STIX Two Math is by the STIX Fonts Project and is licensed
under the SIL Open Font License, in `STIX-OFL.txt`. All three come from CTAN.

Beresta Symbols is a part of DejaVu Sans, its arrows, geometric shapes, miscellaneous symbols, and
dingbats, renamed as its license asks of a changed copy. It sets a symbol the chosen font lacks
before any font of one device's is tried, so the app's bars and a symbol in a note look the same on
every device. DejaVu Sans is by the DejaVu fonts team after Bitstream Vera, and is licensed under
the Bitstream Vera license, in `DEJAVU-LICENSE.txt`.
