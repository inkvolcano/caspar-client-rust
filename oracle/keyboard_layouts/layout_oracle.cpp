// The original's shortcuts under other keyboard layouts (item 279), with
// Qt's own key handling for X11 and Wayland: the layout is compiled by
// xkbcommon from its RMLVO names (as setxkbmap would), each key code is
// pressed with its modifier keys held in an xkb_state, and the press goes
// through what Qt's xcb plugin does with it:
//   - the keysym: xkb_state_key_get_one_sym;
//   - the modifiers: QXkbCommon::modifiers;
//   - the QKeyEvent key: QXkbCommon::keysymToQtKey (with its Latin fallback
//     for Ctrl on non-Latin layouts);
//   - the keys QShortcutMap tries: QXkbCommon::possibleKeys, and a shortcut
//     fires when exactly one registered sequence equals one of them (more
//     than one is "ambiguous", as QShortcutMap's identicals).
// The client registers its shortcuts on the main window, so the registered
// list is shortcuts.txt (QKeySequence portable text, one per line).
//
//   layout_oracle shortcuts.txt layout[:variant]...  > keyboard_layouts.txt
//
// Each line: layout | key code | modifier keys held | keysym (hex) |
// Qt's modifiers (S C A M) | the key event the focused widget gets when no
// shortcut takes it | the shortcut fired.
//
// Built and run by oracle/keyboard_layouts/build.sh. Needs
// qt6-base-private-dev and libxkbcommon-dev; no X server.
#include <QtCore/QFile>
#include <QtCore/QTextStream>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtGui/QKeySequence>
#include <QtGui/private/qxkbcommon_p.h>
#include <xkbcommon/xkbcommon.h>

static QString mods(Qt::KeyboardModifiers m)
{
    QString s;
    if (m & Qt::ShiftModifier) s += "S";
    if (m & Qt::ControlModifier) s += "C";
    if (m & Qt::AltModifier) s += "A";
    if (m & Qt::MetaModifier) s += "M";
    return s.isEmpty() ? "-" : s;
}

int main(int argc, char* argv[])
{
    if (argc < 3)
    {
        fprintf(stderr, "usage: %s shortcuts.txt layout[:variant]...\n", argv[0]);
        return 2;
    }
    QGuiApplication app(argc, argv);
    QList<QPair<int, QString>> shortcuts;
    QFile file(argv[1]);
    file.open(QFile::ReadOnly);
    QTextStream in(&file);
    while (!in.atEnd())
    {
        const QString line = in.readLine().trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        const QKeySequence seq = QKeySequence::fromString(line, QKeySequence::PortableText);
        shortcuts << qMakePair(seq[0].toCombined(), line);
    }

    QList<int> mainBlock;
    for (int k = 10; k <= 21; k++) mainBlock << k;
    for (int k = 24; k <= 35; k++) mainBlock << k;
    for (int k = 38; k <= 49; k++) mainBlock << k;
    for (int k = 51; k <= 61; k++) mainBlock << k;
    mainBlock << 94; // the ISO key beside the left Shift (<LSGT>)
    const QList<int> special = {9, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 95, 96,
                                110, 115, 118, 119, 36, 111, 116, 113, 114};
    struct Held { const char* name; QList<int> codes; };
    // 37 Control_L, 50 Shift_L, 64 Alt_L, 108 the right Alt (AltGr where the layout has one).
    const QList<Held> forMain = {{"Ctrl", {37}}, {"Ctrl+Shift", {37, 50}}, {"Shift", {50}},
                                 {"AltGr", {108}}, {"Ctrl+AltGr", {37, 108}}, {"Alt", {64}}};
    const QList<Held> forSpecial = {{"", {}}, {"Shift", {50}}, {"Ctrl", {37}}, {"Alt", {64}}, {"Ctrl+Shift", {37, 50}}};

    QTextStream out(stdout);
    xkb_context* context = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    for (int a = 2; a < argc; a++)
    {
        const QStringList parts = QString(argv[a]).split(':');
        const QByteArray layout = parts[0].toUtf8();
        const QByteArray variant = parts.value(1).toUtf8();
        xkb_rule_names names = {"evdev", "pc105", layout.constData(), variant.constData(), ""};
        xkb_keymap* keymap = xkb_keymap_new_from_names(context, &names, XKB_KEYMAP_COMPILE_NO_FLAGS);
        if (keymap == nullptr)
        {
            fprintf(stderr, "no keymap %s\n", argv[a]);
            return 3;
        }
        auto press = [&](int code, const Held& held) {
            xkb_state* state = xkb_state_new(keymap);
            for (int m : held.codes)
                xkb_state_update_key(state, m, XKB_KEY_DOWN);
            const xkb_keysym_t sym = xkb_state_key_get_one_sym(state, code);
            const Qt::KeyboardModifiers modifiers = QXkbCommon::modifiers(state);
            const int key = QXkbCommon::keysymToQtKey(sym, modifiers, state, code, false, false);
            QKeyEvent event(QEvent::KeyPress, key, modifiers, code, sym, 0,
                            QXkbCommon::lookupString(state, code));
            const QList<int> possible = QXkbCommon::possibleKeys(state, &event, false, false);
            QStringList fired;
            for (int candidate : possible)
                for (const auto& s : shortcuts)
                    if (s.first == candidate && !fired.contains(s.second))
                        fired << s.second;
            QString delivered = "-";
            if (key != 0 && key != Qt::Key_unknown)
                delivered = QKeySequence(QKeyCombination::fromCombined(key | int(modifiers)))
                                .toString(QKeySequence::PortableText);
            out << argv[a] << " | " << code << " | " << held.name << " | " << QString::number(sym, 16) << " | "
                << mods(modifiers) << " | " << delivered << " | "
                << (fired.isEmpty() ? "-" : fired.size() > 1 ? "ambiguous " + fired.join(" ") : fired[0]) << "\n";
            xkb_state_unref(state);
        };
        for (int code : mainBlock)
            for (const Held& h : forMain)
                press(code, h);
        for (int code : special)
            for (const Held& h : forSpecial)
                press(code, h);
        xkb_keymap_unref(keymap);
    }
    xkb_context_unref(context);
    out.flush();
    return 0;
}
