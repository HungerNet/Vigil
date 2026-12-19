// Vigil.exe's C++ launcher: one frame (launcher_view.h), moved out of launcher.cpp's loop unchanged.

#include "launcher_view.h"

#include "../ui/icons.h"
#include "../ui/motion.h"
#include "../ui/theme.h"

#include <algorithm>
#include <cmath>
#include <tuple>

namespace vigil::launcher {
using namespace vigil::ui;

namespace {

void drawStep(Renderer& r, Fonts& f, const Theme& t, float x, float y, const Step& s, double now) {
    const float cx = x + 10.f, cy = y + 10.f;
    switch (s.state) {
        case StepState::Pending:
            r.ring(cx, cy, 8.f, 1.5f, t.textFaint.alpha(0.6f));
            break;
        case StepState::Active: {
            r.ring(cx, cy, 8.f, 2.f, t.accent.withAlpha(0.18f));
            const float a = static_cast<float>(std::fmod(now * 5.0, 6.2831853));
            r.arc(cx, cy, 8.f, 2.f, a, a + 1.9f, t.accent, true);
            break;
        }
        case StepState::Done: {
            const float k = ease::outBack(motion::progress(now, s.changedAt, 0.3f), 2.f);
            r.circle(cx, cy, 9.f * std::min(1.f, k), t.sevClear.withAlpha(0.18f));
            drawIcon(r, Icon::Check, cx - 6.f, cy - 6.f, 12.f, t.sevClear.alpha(std::min(1.f, k)), 2.f);
            break;
        }
        case StepState::Failed:
            r.circle(cx, cy, 9.f, t.sevCritical.withAlpha(0.18f));
            drawIcon(r, Icon::Close, cx - 5.f, cy - 5.f, 10.f, t.sevCritical, 2.f);
            break;
    }
    const Color tc = s.state == StepState::Pending ? t.textFaint : t.text;
    f.draw(r, type::BodyStrong, x + 30.f, y + 1.f, s.title, tc);
    if (!s.detail.empty() && s.state != StepState::Pending) {
        f.draw(r, type::Small, x + 30.f + f.width(type::BodyStrong, s.title) + 10.f, y + 2.f, s.detail, t.textMuted, Align::Left, 220.f);
    }
}

}  // namespace

Snapshot snapshotOf(Shared& g) {
    Snapshot snap;
    std::lock_guard<std::mutex> lk(g.mu);
    for (int i = 0; i < 4; ++i) snap.steps[i] = g.steps[i];
    snap.finished = g.finished;
    snap.success = g.success;
    snap.headline = g.headline;
    snap.message = g.message;
    snap.finishedAt = g.finishedAt;
    return snap;
}

void drawFrame(Renderer& renderer, Fonts& fonts, const Snapshot& snap, double now, double openedAt, float g_mx, float g_my,
               const std::string& version, std::vector<ButtonHit>& g_buttons) {
    const Theme& t = theme();
    const float W = static_cast<float>(kW), H = static_cast<float>(kH);
    const float in = ease::emphasized(motion::progress(now, openedAt, 0.35f));
    renderer.roundRectGradient({0, 0, W, H}, 0.f, t.windowTop, t.windowBottom);
    renderer.shadow({30.f, -110.f, 240.f, 150.f}, 75.f, 150.f, t.accent.withAlpha(0.07f), 0.f);
    renderer.pushAlpha(in);
    g_buttons.clear();

    // Header.
    const float lx = 30.f, ly = 30.f;
    drawLogo(renderer, lx, ly, 34.f, t.text, snap.finished && !snap.success ? t.sevCritical : t.accent);
    fonts.draw(renderer, type::Wordmark, lx + 48.f, ly + 3.f, "VIGIL", t.text);
    fonts.draw(renderer, type::Caption, lx + 48.f, ly + 21.f, std::string("Version ") + version, t.textFaint);
    // Close button.
    {
        const Rect cr{W - 46.f, 18.f, 28.f, 28.f};
        const bool h = cr.contains(g_mx, g_my);
        if (h) renderer.roundRect(cr, 7.f, t.surfaceHover);
        drawIcon(renderer, Icon::Close, cr.x + 7.f, cr.y + 7.f, 14.f, h ? t.text : t.textMuted);
        g_buttons.push_back({cr, 1});
    }

    // Headline.
    const Color hc = !snap.finished ? t.text : snap.success ? t.text : t.sevCritical;
    fonts.draw(renderer, type::Heading, 30.f, 92.f, snap.headline, hc);
    // Steps.
    float sy = 140.f;
    for (int i = 0; i < 4; ++i) {
        drawStep(renderer, fonts, t, 30.f, sy, snap.steps[i], now);
        sy += 30.f;
    }
    // Footer: message + buttons.
    if (snap.finished) {
        renderer.rect({30.f, H - 76.f, W - 60.f, 1.f}, t.divider);
        fonts.drawWrapped(renderer, type::Small, 30.f, H - 62.f, snap.success ? W - 60.f : W - 230.f, snap.message, t.textMuted, 3.f, 3);
        if (snap.success) {
            const float f = static_cast<float>(std::clamp(1.0 - (now - snap.finishedAt) / 3.2, 0.0, 1.0));
            renderer.roundRect({30.f, H - 10.f, (W - 60.f) * f, 2.f}, 1.f, t.accent.alpha(0.5f));
        } else {
            const Rect logs{W - 190.f, H - 58.f, 88.f, 32.f};
            const Rect close{W - 94.f, H - 58.f, 64.f, 32.f};
            for (const auto& [rcb, label, id, primary] :
                 {std::tuple<Rect, const char*, int, bool>{logs, "Open logs", 2, false}, {close, "Close", 1, true}}) {
                const bool h = rcb.contains(g_mx, g_my);
                renderer.roundRect(rcb, t.radiusControl, primary ? t.accent.lighter(h ? 0.08f : 0.f) : t.surfaceRaised.mix(t.surfaceHover, h ? 1.f : 0.f));
                if (!primary) renderer.roundRectStroke(rcb, t.radiusControl, 1.f, t.borderStrong);
                fonts.draw(renderer, type::BodyStrong, rcb.cx(), rcb.cy() - fonts.lineHeight(type::BodyStrong) * 0.5f, label,
                           primary ? t.textOnAccent : t.text, Align::Center);
                g_buttons.push_back({rcb, id});
            }
        }
    } else {
        fonts.draw(renderer, type::Small, 30.f, H - 40.f, "Keep this window open until Vigil is active.", t.textFaint);
    }
    renderer.popAlpha();
}

}  // namespace vigil::launcher
