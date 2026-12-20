#include "file_taps.h"

#include "../core/file_events.h"
#include "vigil_tape.h"

namespace vigil::shadow {
namespace {

void record(files::Write kind, const std::string& path, const char* data, std::size_t len) {
    const uint16_t op = kind == files::Write::Replace ? tape::file::kReplace : tape::file::kAppend;
    tape::Call call(tape::kFile, op,
                    {tape::Bytes(path.data(), path.size()), tape::U64(len), tape::U64(files::digest(data, len))});
}

}  // namespace

void installFileTaps() { files::setObserver(&record); }

}  // namespace vigil::shadow
