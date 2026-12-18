#include "key_names.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

namespace vigil {

std::string keyName(int vk) {
    switch (vk) {
        case VK_RSHIFT: return "Right Shift";
        case VK_LSHIFT: return "Left Shift";
        case VK_RCONTROL: return "Right Ctrl";
        case VK_LCONTROL: return "Left Ctrl";
        case VK_RMENU: return "Right Alt";
        case VK_LMENU: return "Left Alt";
        case VK_INSERT: return "Insert";
        case VK_DELETE: return "Delete";
        case VK_HOME: return "Home";
        case VK_END: return "End";
        case VK_PRIOR: return "Page Up";
        case VK_NEXT: return "Page Down";
        case VK_UP: return "Up";
        case VK_DOWN: return "Down";
        case VK_LEFT: return "Left";
        case VK_RIGHT: return "Right";
        case VK_XBUTTON1: return "Mouse 4";
        case VK_XBUTTON2: return "Mouse 5";
        case 0: return "None";
        default: break;
    }
    if (vk >= VK_F1 && vk <= VK_F24) return "F" + std::to_string(vk - VK_F1 + 1);
    UINT scan = MapVirtualKeyA(static_cast<UINT>(vk), MAPVK_VK_TO_VSC);
    char name[64] = {};
    if (scan && GetKeyNameTextA(static_cast<LONG>(scan << 16), name, sizeof(name)) > 0) return name;
    return "Key " + std::to_string(vk);
}

}  // namespace vigil
