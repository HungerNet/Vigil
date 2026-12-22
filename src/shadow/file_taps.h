// The files the runtime writes, on the tape's `file` channel (P9_PLAN.md §4.2): installed as core/file_events'
// observer in Vigil.dll. Each write is recorded as its path, size and FNV-1a 64 digest (an output).
#pragma once

namespace vigil::shadow {

void installFileTaps();

}  // namespace vigil::shadow
