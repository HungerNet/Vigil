#pragma once
// Vigil — resource identifiers shared by the .rc scripts (vigil.rc, launcher.rc) and the code that loads
// them: Vigil.dll's font resources (rust/crates/vigil-runtime/src/sys/ui.rs), the launcher's icon, fonts and embedded
// runtime (rust/crates/vigil-launcher/src/lib.rs, module `res`, mirrors these numbers).

#define VIGIL_RES_FONT_REGULAR 201
#define VIGIL_RES_FONT_MEDIUM 202
#define VIGIL_RES_FONT_SEMIBOLD 203
#define VIGIL_RES_FONT_DISPLAY 204
#define VIGIL_RES_APP_ICON 1
#define VIGIL_RES_EMBEDDED_DLL 301
