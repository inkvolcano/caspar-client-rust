// Oracle for QDialogButtonBox and QMessageBox behaviour: the order buttons are
// laid out in for each platform layout, the default button, where focus
// starts, and what Enter and Esc do. Reads cases (see dialogs.cases) on stdin
// and writes one line per case and layout. Runs on the offscreen platform.
//
// The layout is forced through a proxy style answering SH_DialogButtonLayout,
// which is where QDialogButtonBox reads it (QCommonStyle asks the platform
// theme: Windows -> WinLayout, macOS -> MacLayout, KDE -> KdeLayout,
// GNOME/GTK desktops -> GnomeLayout, other Linux desktops -> WinLayout).
#include <QtCore/QTextStream>
#include <QtCore/QTimer>
#include <QtTest/QTest>
#include <QtWidgets/QApplication>
#include <QtWidgets/QBoxLayout>
#include <QtWidgets/QDialog>
#include <QtWidgets/QDialogButtonBox>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QProxyStyle>
#include <QtWidgets/QPushButton>
#include <QtWidgets/QVBoxLayout>

static int g_layout = 0;

class LayoutStyle : public QProxyStyle
{
public:
    int styleHint(StyleHint hint, const QStyleOption* option, const QWidget* widget, QStyleHintReturn* ret) const override
    {
        if (hint == SH_DialogButtonLayout)
            return g_layout;
        return QProxyStyle::styleHint(hint, option, widget, ret);
    }
};

struct Case
{
    QString kind, name;
    QStringList std;              // standard buttons, in the order given
    QList<QPair<QString, QString>> custom; // text, role
    QString def, esc;             // default / escape button text ("" = none)
    QString nofocus;              // "all" or "" (buttons set to Qt::NoFocus)
    QString rename;               // Std=Text: setText on a standard button
    bool field = false;           // a line edit before the box has focus
    bool details = false;         // setDetailedText
    QStringList row;              // fx: plain QPushButtons ("~" stretch, "!" suffix = Qt::NoFocus)
};

static QMessageBox::StandardButton stdButton(const QString& s)
{
    static const QMap<QString, QMessageBox::StandardButton> map = {
        {"Ok", QMessageBox::Ok}, {"Save", QMessageBox::Save}, {"SaveAll", QMessageBox::SaveAll},
        {"Open", QMessageBox::Open}, {"Yes", QMessageBox::Yes}, {"YesToAll", QMessageBox::YesToAll},
        {"No", QMessageBox::No}, {"NoToAll", QMessageBox::NoToAll}, {"Abort", QMessageBox::Abort},
        {"Retry", QMessageBox::Retry}, {"Ignore", QMessageBox::Ignore}, {"Close", QMessageBox::Close},
        {"Cancel", QMessageBox::Cancel}, {"Discard", QMessageBox::Discard}, {"Help", QMessageBox::Help},
        {"Apply", QMessageBox::Apply}, {"Reset", QMessageBox::Reset}, {"RestoreDefaults", QMessageBox::RestoreDefaults}};
    return map.value(s, QMessageBox::NoButton);
}

static QMessageBox::ButtonRole role(const QString& s)
{
    static const QMap<QString, QMessageBox::ButtonRole> map = {
        {"Accept", QMessageBox::AcceptRole}, {"Reject", QMessageBox::RejectRole},
        {"Destructive", QMessageBox::DestructiveRole}, {"Action", QMessageBox::ActionRole},
        {"Help", QMessageBox::HelpRole}, {"Yes", QMessageBox::YesRole}, {"No", QMessageBox::NoRole},
        {"Apply", QMessageBox::ApplyRole}, {"Reset", QMessageBox::ResetRole}};
    return map.value(s, QMessageBox::InvalidRole);
}

static QString label(QAbstractButton* b)
{
    if (b == nullptr)
        return "-";
    QString t = b->text();
    return t.remove('&');
}

// Builds the dialog; returns it and its button box.
static QDialog* build(const Case& c, QDialogButtonBox** boxOut, QMessageBox** mbOut)
{
    *mbOut = nullptr;
    if (c.kind == "mb")
    {
        QMessageBox* mb = new QMessageBox();
        mb->setText("text");
        if (c.details)
            mb->setDetailedText("details");
        QMessageBox::StandardButtons mask;
        for (const QString& s : c.std)
            mask |= stdButton(s);
        if (c.kind == "mb" && c.name.startsWith("static-"))
        {
            // QMessageBox::question/warning/information: buttons added in mask
            // order, the first AcceptRole one is the default unless one is given.
            QDialogButtonBox* bb = mb->findChild<QDialogButtonBox*>();
            uint m = QMessageBox::FirstButton;
            while (m <= QMessageBox::LastButton)
            {
                uint sb = uint(mask) & m;
                m <<= 1;
                if (!sb)
                    continue;
                QPushButton* button = mb->addButton(QMessageBox::StandardButton(sb));
                if (mb->defaultButton())
                    continue;
                if ((c.def.isEmpty() && bb->buttonRole(button) == QDialogButtonBox::AcceptRole)
                    || (!c.def.isEmpty() && sb == uint(stdButton(c.def))))
                    mb->setDefaultButton(button);
            }
        }
        else
        {
            if (mask)
                mb->setStandardButtons(mask);
            QMap<QString, QPushButton*> customs;
            for (const auto& p : c.custom)
                customs[p.first] = mb->addButton(p.first, role(p.second));
            if (!c.rename.isEmpty())
            {
                const QStringList kv = c.rename.split('=');
                mb->button(stdButton(kv[0]))->setText(kv[1]);
            }
            if (!c.def.isEmpty())
            {
                if (customs.contains(c.def))
                    mb->setDefaultButton(customs[c.def]);
                else
                    mb->setDefaultButton(stdButton(c.def));
            }
            if (!c.esc.isEmpty())
            {
                if (customs.contains(c.esc))
                    mb->setEscapeButton(customs[c.esc]);
                else
                    mb->setEscapeButton(stdButton(c.esc));
            }
        }
        if (c.nofocus == "all")
            for (QAbstractButton* b : mb->buttons())
                b->setFocusPolicy(Qt::NoFocus);
        *boxOut = mb->findChild<QDialogButtonBox*>();
        *mbOut = mb;
        return mb;
    }

    QDialog* d = new QDialog();
    QVBoxLayout* layout = new QVBoxLayout(d);
    if (c.field)
        layout->addWidget(new QLineEdit(d));
    if (c.kind == "fx")
    {
        // Plain push buttons in a row, as the client's .ui dialogs have them;
        // a button named OK accepts, Cancel and Close reject.
        QDialogButtonBox* holder = new QDialogButtonBox(d); // only to report the row
        holder->setVisible(false);
        QHBoxLayout* row = new QHBoxLayout();
        for (QString t : c.row)
        {
            if (t == "~")
            {
                row->addStretch();
                continue;
            }
            const bool noFocus = t.endsWith('!');
            if (noFocus)
                t.chop(1);
            QPushButton* b = new QPushButton(t, d);
            if (noFocus)
                b->setFocusPolicy(Qt::NoFocus);
            if (t.remove('&') == "OK")
                QObject::connect(b, &QPushButton::clicked, d, &QDialog::accept);
            else if (t == "Cancel" || t == "Close")
                QObject::connect(b, &QPushButton::clicked, d, &QDialog::reject);
            row->addWidget(b);
        }
        layout->addLayout(row);
        *boxOut = holder;
        return d;
    }
    QDialogButtonBox::StandardButtons mask;
    for (const QString& s : c.std)
        mask |= QDialogButtonBox::StandardButton(int(stdButton(s)));
    QDialogButtonBox* bb = new QDialogButtonBox(mask, d);
    for (const auto& p : c.custom)
        bb->addButton(p.first, QDialogButtonBox::ButtonRole(int(role(p.second))));
    QObject::connect(bb, &QDialogButtonBox::accepted, d, &QDialog::accept);
    QObject::connect(bb, &QDialogButtonBox::rejected, d, &QDialog::reject);
    layout->addWidget(bb);
    *boxOut = bb;
    return d;
}

static QString order(QDialogButtonBox* bb)
{
    QBoxLayout* l = bb->findChild<QBoxLayout*>();
    QStringList out;
    for (int i = 0; i < l->count(); ++i)
    {
        QLayoutItem* item = l->itemAt(i);
        if (item->widget())
        {
            if (item->widget()->isVisibleTo(bb))
                out << label(qobject_cast<QAbstractButton*>(item->widget()));
        }
        else if (item->spacerItem())
        {
            // A stretch expands; a fixed gap (MacLayout's destructive gap) does not.
            out << (item->spacerItem()->expandingDirections() ? QString("~") : QString("_"));
        }
    }
    return out.join("|");
}

// Shows the dialog, presses key (or none) and reports which button was pressed.
static QString press(const Case& c, int key, QString* def, QString* focus)
{
    QDialogButtonBox* bb;
    QMessageBox* mb;
    QDialog* d = build(c, &bb, &mb);
    QString clicked = "-";
    const QList<QPushButton*> all = c.kind == "fx" ? d->findChildren<QPushButton*>() : QList<QPushButton*>();
    QList<QAbstractButton*> buttons = c.kind == "fx" ? QList<QAbstractButton*>(all.begin(), all.end()) : bb->buttons();
    for (QAbstractButton* b : buttons)
        QObject::connect(b, &QAbstractButton::clicked, [&clicked, b]() { clicked = label(b); });
    bool finished = false;
    QObject::connect(d, &QDialog::finished, [&finished](int) { finished = true; });
    d->show();
    QApplication::processEvents();
    if (def)
    {
        *def = "-";
        // Read again: QMessageBox adds its automatic OK when shown.
        if (c.kind != "fx")
            buttons = bb->buttons();
        for (QAbstractButton* b : buttons)
            if (auto* pb = qobject_cast<QPushButton*>(b); pb && pb->isDefault())
                *def = label(pb);
        QWidget* fw = QApplication::focusWidget();
        *focus = fw == nullptr ? "-" : qobject_cast<QAbstractButton*>(fw) ? label(qobject_cast<QAbstractButton*>(fw))
                                 : QString(fw->metaObject()->className());
    }
    if (key)
    {
        QWidget* target = QApplication::focusWidget() ? QApplication::focusWidget() : d;
        QTest::keyClick(target, Qt::Key(key));
        QApplication::processEvents();
    }
    QString result = clicked;
    if (clicked == "-" && finished)
        result = "closed";
    else if (clicked == "-")
        result = "nothing";
    d->hide();
    delete d;
    return result;
}

int main(int argc, char** argv)
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QApplication app(argc, argv);
    QApplication::setStyle(new LayoutStyle);
    QTextStream in(stdin), out(stdout);
    static const char* names[] = {"win", "mac", "kde", "gnome"};
    while (!in.atEnd())
    {
        const QString line = in.readLine().trimmed();
        if (line.isEmpty() || line.startsWith('#'))
            continue;
        // kind name key=value;key=value
        const QStringList parts = line.split(' ', Qt::SkipEmptyParts);
        Case c;
        c.kind = parts[0];
        c.name = parts[1];
        const QString rest = line.section(' ', 2);
        for (const QString& kv : rest.split(';', Qt::SkipEmptyParts))
        {
            const QString k = kv.section('=', 0, 0).trimmed(), v = kv.section('=', 1).trimmed();
            if (k == "std")
                c.std = v.split('|', Qt::SkipEmptyParts);
            else if (k == "custom")
                for (const QString& p : v.split(',', Qt::SkipEmptyParts))
                    c.custom << qMakePair(p.section(':', 0, 0), p.section(':', 1));
            else if (k == "default")
                c.def = v;
            else if (k == "escape")
                c.esc = v;
            else if (k == "nofocus")
                c.nofocus = v;
            else if (k == "rename")
                c.rename = v;
            else if (k == "field")
                c.field = v == "1";
            else if (k == "details")
                c.details = v == "1";
            else if (k == "row")
                c.row = v.split(',', Qt::SkipEmptyParts);
        }
        for (int l = 0; l < 4; ++l)
        {
            g_layout = l;
            QDialogButtonBox* bb;
            QMessageBox* mb;
            QDialog* d = build(c, &bb, &mb);
            d->show();
            QApplication::processEvents();
            const QString ord = c.kind == "fx" ? c.row.join("|").remove(QChar(0x21)).remove(QChar(0x26)) : order(bb);
            delete d;
            QString def, focus;
            press(c, 0, &def, &focus);
            const QString enter = press(c, Qt::Key_Return, nullptr, nullptr);
            const QString esc = press(c, Qt::Key_Escape, nullptr, nullptr);
            out << c.name << ' ' << names[l] << " order=" << ord << " default=" << def << " focus=" << focus
                << " enter=" << enter << " esc=" << esc << '\n';
        }
    }
    return 0;
}
