# ErFlasher MDM Tools — Rust Edition

## RESOURCE FILES NEEDED

Copy these 3 files from the original Python project's src/resources/ directory:

1. xtension1.pdf — encrypted Info.plist template
2. xtension2.pdf — encrypted Manifest.plist template  
3. libiMobileeDevice.dylib — encrypted backup archive

Place them in this esources/ directory before building.

These files are compiled INTO the binary via include_bytes!() — 
they will NOT exist as separate files in the release.
