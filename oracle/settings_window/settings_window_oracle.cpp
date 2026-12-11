// Settings window oracle (work item 162): the original SettingsDialog, built
// from the client's own sources, has every input changed once the way a person
// would change it, then OK pressed. For each change it prints what the window
// wrote to the database (every table, against a database where OK alone was
// pressed first), which EventManager / dialog signals fired, which message
// boxes came up, and what the change set going in the client's singletons
// (meter clip level, sheet cache server, keep awake, the style sheet).
//
// crates/caspar-ui/tests/settings_window.rs makes the same change in the Rust
// window, read from the golden file this writes, and compares.
//
//   settings_window_oracle > settings_window.golden
//
// HOME must be an empty folder (the build script makes one) and
// QT_QPA_PLATFORM=offscreen. Built by oracle/settings_window/build.sh against
// the built client libraries.

#include <QtCore/QCoreApplication>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QMetaMethod>
#include <QtCore/QRegularExpression>
#include <QtCore/QTimer>
#include <QtSql/QSqlDatabase>
#include <QtSql/QSqlError>
#include <QtSql/QSqlQuery>
#include <QtSql/QSqlRecord>
#include <QtWidgets/QAbstractSpinBox>
#include <QtWidgets/QApplication>
#include <QtWidgets/QCheckBox>
#include <QtWidgets/QComboBox>
#include <QtWidgets/QDialog>
#include <QtWidgets/QDoubleSpinBox>
#include <QtWidgets/QFormLayout>
#include <QtWidgets/QGridLayout>
#include <QtWidgets/QGroupBox>
#include <QtWidgets/QKeySequenceEdit>
#include <QtWidgets/QLabel>
#include <QtWidgets/QLineEdit>
#include <QtWidgets/QListWidget>
#include <QtWidgets/QMessageBox>
#include <QtWidgets/QRadioButton>
#include <QtWidgets/QSlider>
#include <QtWidgets/QSpinBox>
#include <QtWidgets/QStackedWidget>
#include <QtWidgets/QTabWidget>

#include <cstdio>

// The dialog's navigation members are private; the oracle only reads them.
#define private public
#define protected public
#include "SettingsDialog.h"
#include "DatabaseManager.h"
#undef private
#undef protected

#include "AppearanceSettings.h"
#include "DatabaseManager.h"
#include "EventManager.h"
#include "GpiManager.h"
#include "Global.h"
#include "KeepAwake.h"
#include "MeterBallistics.h"
#include "SheetCacheServer.h"

static QStringList fired;
static QStringList modals;

// Records any signal it is connected to by the signal's name.
class Recorder : public QObject
{
public:
    QList<QByteArray> names;

    void watch(QObject* sender, const QString& prefix)
    {
        const QMetaObject* meta = sender->metaObject();
        for (int i = QObject::staticMetaObject.methodCount(); i < meta->methodCount(); i++)
        {
            const QMetaMethod method = meta->method(i);
            if (method.methodType() != QMetaMethod::Signal)
                continue;
            // Only the class's own signals, not QDialog's.
            if (i < meta->methodOffset() && prefix != "event")
                continue;
            const int slot = this->metaObject()->methodCount() + this->names.count();
            this->names.append((prefix + ":" + QString::fromLatin1(method.name())).toUtf8());
            QMetaObject::connect(sender, i, this, slot, Qt::DirectConnection);
        }
    }

    int qt_metacall(QMetaObject::Call call, int id, void** args) override
    {
        id = QObject::qt_metacall(call, id, args);
        if (id < 0 || call != QMetaObject::InvokeMetaMethod)
            return id;
        if (id < this->names.count())
            fired.append(QString::fromUtf8(this->names.at(id)));
        return -1;
    }
};

static QString esc(QString s)
{
    s.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t").replace("|", "\\p");
    return s;
}

static QString plain(QString text)
{
    static const QRegularExpression tags("<[^>]*>");
    text = text.remove(tags).replace('\n', ' ').simplified();
    if (text.endsWith(" *"))
        text.chop(2);
    if (text.endsWith(':'))
        text.chop(1);
    return text.replace("&&", "\x01").remove('&').replace("\x01", "&");
}

// The layout that holds `w` directly, searched from `layout` down.
static QLayout* holder(QLayout* layout, QWidget* w)
{
    if (layout == nullptr)
        return nullptr;
    if (layout->indexOf(w) >= 0)
        return layout;
    for (int i = 0; i < layout->count(); i++)
    {
        if (QLayout* inner = layout->itemAt(i)->layout())
        {
            if (QLayout* found = holder(inner, w))
                return found;
        }
    }
    return nullptr;
}

static QLayout* parentLayoutOf(QLayout* layout, QLayout* child)
{
    if (layout == nullptr)
        return nullptr;
    for (int i = 0; i < layout->count(); i++)
    {
        QLayout* inner = layout->itemAt(i)->layout();
        if (inner == child)
            return layout;
        if (inner != nullptr)
        {
            if (QLayout* found = parentLayoutOf(inner, child))
                return found;
        }
    }
    return nullptr;
}

// The text a person reads beside an editor: its own text for check boxes, the
// label in column 0 of its grid row, the form label, or the last label before
// it in its row.
static QString labelOf(QWidget* w)
{
    if (QAbstractButton* button = qobject_cast<QAbstractButton*>(w))
    {
        if (!button->text().isEmpty())
            return plain(button->text());
    }
    QWidget* parent = w->parentWidget();
    QLayout* top = parent != nullptr ? parent->layout() : nullptr;
    QLayout* layout = holder(top, w);
    QLayoutItem* self = nullptr;
    for (int i = 0; layout != nullptr && i < layout->count(); i++)
    {
        if (layout->itemAt(i)->widget() == w)
            self = layout->itemAt(i);
    }
    // Up through row layouts: the label before it, else where the row sits.
    QObject* item = w;
    while (layout != nullptr)
    {
        if (QFormLayout* form = qobject_cast<QFormLayout*>(layout))
        {
            QWidget* field = qobject_cast<QWidget*>(item);
            QWidget* label = field != nullptr ? form->labelForField(field) : form->labelForField(qobject_cast<QLayout*>(item));
            if (QLabel* l = qobject_cast<QLabel*>(label))
                return plain(l->text());
        }
        if (QGridLayout* grid = qobject_cast<QGridLayout*>(layout))
        {
            int at = -1;
            for (int i = 0; i < grid->count(); i++)
            {
                QLayoutItem* it = grid->itemAt(i);
                if (it->widget() == item || it->layout() == item)
                    at = i;
            }
            if (at >= 0)
            {
                int r = 0, c = 0, rs = 0, cs = 0;
                grid->getItemPosition(at, &r, &c, &rs, &cs);
                for (int col = c - 1; col >= 0; col--)
                {
                    QLayoutItem* first = grid->itemAtPosition(r, col);
                    if (first != nullptr && qobject_cast<QLabel*>(first->widget()) != nullptr)
                    {
                        const QString text = plain(qobject_cast<QLabel*>(first->widget())->text());
                        if (!text.isEmpty())
                            return text;
                    }
                }
            }
        }
        if (QBoxLayout* box = qobject_cast<QBoxLayout*>(layout))
        {
            int at = -1;
            for (int i = 0; i < box->count(); i++)
            {
                QLayoutItem* it = box->itemAt(i);
                if (it->widget() == item || it->layout() == item)
                    at = i;
            }
            for (int i = at - 1; i >= 0; i--)
            {
                if (QLabel* l = qobject_cast<QLabel*>(box->itemAt(i)->widget()))
                {
                    const QString text = plain(l->text());
                    if (!text.isEmpty())
                        return text;
                }
            }
        }
        QLayout* up = parentLayoutOf(top, layout);
        item = layout;
        layout = up;
    }
    Q_UNUSED(self);
    // Placed by geometry (the .ui tabs): the nearest label to its left on the
    // same line.
    if (parent != nullptr && top == nullptr)
    {
        const QRect g = w->geometry();
        QLabel* best = nullptr;
        int distance = 1 << 30;
        for (QLabel* l : parent->findChildren<QLabel*>(Qt::FindDirectChildrenOnly))
        {
            const QRect lg = l->geometry();
            if (qAbs(lg.center().y() - g.center().y()) > 8 || lg.right() > g.left() || plain(l->text()).isEmpty())
                continue;
            if (g.left() - lg.right() < distance)
            {
                distance = g.left() - lg.right();
                best = l;
            }
        }
        if (best != nullptr)
            return plain(best->text());
    }
    if (!w->accessibleName().isEmpty())
        return plain(w->accessibleName());
    for (QWidget* p = w->parentWidget(); p != nullptr; p = p->parentWidget())
    {
        if (QGroupBox* group = qobject_cast<QGroupBox*>(p))
            return "[" + plain(group->title()) + "]";
    }
    return "?";
}

static QString groupOf(QWidget* w)
{
    for (QWidget* p = w->parentWidget(); p != nullptr; p = p->parentWidget())
    {
        if (QGroupBox* group = qobject_cast<QGroupBox*>(p))
            return plain(group->title());
    }
    return QString();
}

struct Input
{
    QWidget* widget = nullptr;
    QString section;
    QString part;
    QString group;
    QString label;
    QString kind;
    QString key;    // the tag, when the row has one
};

static QString kindOf(QWidget* w)
{
    if (qobject_cast<QCheckBox*>(w)) return "check";
    if (qobject_cast<QRadioButton*>(w)) return "radio";
    if (qobject_cast<QDoubleSpinBox*>(w)) return "double";
    if (qobject_cast<QSpinBox*>(w)) return "int";
    if (qobject_cast<QComboBox*>(w)) return "combo";
    if (qobject_cast<QKeySequenceEdit*>(w)) return "hotkey";
    if (qobject_cast<QLineEdit*>(w))
    {
        // Line edits inside spin boxes, combos and key sequence edits are theirs.
        for (QWidget* p = w->parentWidget(); p != nullptr; p = p->parentWidget())
        {
            if (qobject_cast<QAbstractSpinBox*>(p) || qobject_cast<QComboBox*>(p) || qobject_cast<QKeySequenceEdit*>(p))
                return QString();
        }
        return "text";
    }
    if (qobject_cast<QSlider*>(w)) return "slider";
    return QString();
}

// Every input in the dialog, section by section, in creation order.
static QList<Input> inputsOf(SettingsDialog* dialog)
{
    QList<Input> out;
    for (int i = 0; i < dialog->sectionStack->count(); i++)
    {
        QWidget* page = dialog->sectionStack->widget(i);
        const QString section = dialog->sectionList->item(i)->text();
        QTabWidget* tabs = qobject_cast<QTabWidget*>(page);
        for (QWidget* w : page->findChildren<QWidget*>())
        {
            const QString kind = kindOf(w);
            if (kind.isEmpty())
                continue;
            Input in;
            in.widget = w;
            in.section = section;
            in.part = section;
            if (tabs != nullptr)
            {
                for (int t = 0; t < tabs->count(); t++)
                {
                    if (tabs->widget(t)->isAncestorOf(w))
                        in.part = tabs->tabText(t);
                }
            }
            in.group = groupOf(w);
            in.label = labelOf(w);
            in.kind = kind;
            for (const auto& tag : dialog->settingTags)
            {
                if (tag.widget == w)
                    in.key = tag.key;
            }
            out.append(in);
        }
    }
    return out;
}

// Puts the section and part on screen, as a person would before changing it.
static void showPart(SettingsDialog* dialog, const Input& in)
{
    for (int i = 0; i < dialog->sectionList->count(); i++)
    {
        if (dialog->sectionList->item(i)->text() == in.section)
        {
            dialog->sectionList->setCurrentRow(i);
            dialog->sectionStack->setCurrentIndex(i);
            if (QTabWidget* tabs = qobject_cast<QTabWidget*>(dialog->sectionStack->widget(i)))
            {
                for (int t = 0; t < tabs->count(); t++)
                {
                    if (tabs->tabText(t) == in.part)
                        tabs->setCurrentIndex(t);
                }
            }
        }
    }
}

// The change, made through the widget with the signals a person's change sends.
static QString change(QWidget* w)
{
    if (QCheckBox* box = qobject_cast<QCheckBox*>(w))
    {
        const bool was = box->isChecked();
        box->click();
        return QString("toggle %1 -> %2").arg(was ? "on" : "off", box->isChecked() ? "on" : "off");
    }
    if (QRadioButton* radio = qobject_cast<QRadioButton*>(w))
    {
        if (radio->isChecked())
            return QString();
        radio->click();
        return "select";
    }
    if (QDoubleSpinBox* box = qobject_cast<QDoubleSpinBox*>(w))
    {
        const double was = box->value();
        double next = was + box->singleStep();
        if (next > box->maximum())
            next = was - box->singleStep();
        box->setValue(next);
        QMetaObject::invokeMethod(box, "editingFinished");
        return QString("set %1 -> %2").arg(QString::number(was, 'f', box->decimals()), QString::number(box->value(), 'f', box->decimals()));
    }
    if (QSpinBox* box = qobject_cast<QSpinBox*>(w))
    {
        const int was = box->value();
        int next = was + box->singleStep();
        if (next > box->maximum())
            next = was - box->singleStep();
        box->setValue(next);
        QMetaObject::invokeMethod(box, "editingFinished");
        return QString("set %1 -> %2").arg(was).arg(box->value());
    }
    if (QComboBox* combo = qobject_cast<QComboBox*>(w))
    {
        if (combo->count() < 2)
            return QString();
        const QString was = combo->currentText();
        const int next = (combo->currentIndex() + 1) % combo->count();
        combo->setCurrentIndex(next);
        QMetaObject::invokeMethod(combo, "activated", Q_ARG(int, next));
        QMetaObject::invokeMethod(combo, "textActivated", Q_ARG(QString, combo->currentText()));
        return QString("choose %1 -> %2").arg(esc(was), esc(combo->currentText()));
    }
    if (QKeySequenceEdit* edit = qobject_cast<QKeySequenceEdit*>(w))
    {
        const QString was = edit->keySequence().toString();
        edit->setKeySequence(QKeySequence("Ctrl+Shift+F12"));
        QMetaObject::invokeMethod(edit, "editingFinished");
        return QString("keys %1 -> %2").arg(esc(was), "Ctrl+Shift+F12");
    }
    if (QLineEdit* edit = qobject_cast<QLineEdit*>(w))
    {
        if (edit->isReadOnly())
            return QString();
        const QString was = edit->text();
        bool number = false;
        const int n = was.toInt(&number);
        QString next;
        if (number)
            next = QString::number(n + 1);
        else if (edit->placeholderText().contains("://") || was.contains("://"))
            next = "http://example.test/changed";
        else
            next = "Changed text";
        edit->setText(next);
        QMetaObject::invokeMethod(edit, "textEdited", Q_ARG(QString, next));
        QMetaObject::invokeMethod(edit, "editingFinished");
        return QString("type %1 -> %2").arg(esc(was), esc(next));
    }
    if (QSlider* slider = qobject_cast<QSlider*>(w))
    {
        const int was = slider->value();
        int next = was + slider->singleStep();
        if (next > slider->maximum())
            next = was - slider->singleStep();
        slider->setValue(next);
        QMetaObject::invokeMethod(slider, "sliderReleased");
        return QString("slide %1 -> %2").arg(was).arg(slider->value());
    }
    return QString();
}

// Every row of every table, as text, keyed by table.
static QMap<QString, QStringList> dumpDatabase()
{
    QMap<QString, QStringList> out;
    QSqlDatabase db = QSqlDatabase::database();
    for (const QString& table : db.tables())
    {
        QSqlQuery query(QString("SELECT * FROM %1").arg(table));
        QStringList rows;
        while (query.next())
        {
            const QSqlRecord record = query.record();
            QStringList fields;
            for (int i = 0; i < record.count(); i++)
            {
                // Configuration rows are found by name; elsewhere the Id is
                // the port, the device or the order.
                if (record.fieldName(i) == "Id" && table == "Configuration")
                    continue;
                fields << record.fieldName(i) + "=" + esc(query.value(i).toString());
            }
            rows << fields.join(",");
        }
        rows.sort();
        out.insert(table, rows);
    }
    return out;
}

static QStringList diff(const QMap<QString, QStringList>& before, const QMap<QString, QStringList>& after)
{
    QStringList out;
    // Configuration by name, so a changed value reads as one change.
    QMap<QString, QString> a, b;
    auto byName = [](const QStringList& rows, QMap<QString, QString>& into) {
        for (const QString& row : rows)
        {
            const int comma = row.indexOf(",Value=");
            into.insert(row.mid(5, comma - 5), comma >= 0 ? row.mid(comma + 7) : QString());
        }
    };
    byName(before.value("Configuration"), a);
    byName(after.value("Configuration"), b);
    QStringList names = a.keys() + b.keys();
    names.removeDuplicates();
    names.sort();
    for (const QString& name : names)
    {
        if (!b.contains(name))
            out << QString("-%1").arg(name);
        else if (a.value(name) != b.value(name) || !a.contains(name))
            out << QString("%1=%2").arg(name, b.value(name));
    }
    QStringList tables = before.keys() + after.keys();
    tables.removeDuplicates();
    tables.sort();
    for (const QString& table : tables)
    {
        if (table == "Configuration")
            continue;
        const QStringList x = before.value(table), y = after.value(table);
        for (const QString& row : x)
            if (!y.contains(row)) out << QString("%1-{%2}").arg(table, row);
        for (const QString& row : y)
            if (!x.contains(row)) out << QString("%1+{%2}").arg(table, row);
    }
    return out;
}

// Every table back to the copy taken after OK alone.
static void restore(const QString& pristine)
{
    QSqlDatabase db = QSqlDatabase::database();
    QSqlQuery query;
    if (!query.exec(QString("ATTACH DATABASE '%1' AS pristine").arg(pristine)))
        qWarning("attach: %s", qPrintable(query.lastError().text()));
    for (const QString& table : db.tables())
    {
        query.exec(QString("DELETE FROM main.%1").arg(table));
        if (!query.exec(QString("INSERT INTO main.%1 SELECT * FROM pristine.%1").arg(table)))
            qWarning("restore %s: %s", qPrintable(table), qPrintable(query.lastError().text()));
    }
    query.exec("DETACH DATABASE pristine");
    // The manager keeps the Configuration table in memory: read it again.
    DatabaseManager::getInstance().settingsLoaded = false;
}

struct Probes
{
    QString channelColor;
    bool headers;
    double clip;
    bool cache;
    bool awake;
    QString sheet;
};

static Probes probe()
{
    const QString channel = QString("%1,%2,%3,%4").arg(ChannelColor::angle()).arg(ChannelColor::offset()).arg(ChannelColor::saturation()).arg(ChannelColor::lightness());
    return Probes{ channel, ColorCache::customizeHeaders(), MeterBallistics::clipDb(), SheetCacheServer::getInstance().isRunning(), KeepAwake::isEnabled(),
                   qApp->styleSheet() };
}

static QStringList effects(const Probes& a, const Probes& b)
{
    QStringList out;
    if (a.channelColor != b.channelColor) out << "channel-color=" + b.channelColor;
    if (a.headers != b.headers) out << QString("headers=%1").arg(b.headers ? "on" : "off");
    if (a.clip != b.clip) out << QString("clip=%1").arg(b.clip);
    if (a.cache != b.cache) out << QString("cache-server=%1").arg(b.cache ? "running" : "stopped");
    if (a.awake != b.awake) out << QString("keep-awake=%1").arg(b.awake ? "on" : "off");
    if (a.sheet != b.sheet) out << "restyled";
    return out;
}

int main(int argc, char** argv)
{
    QApplication app(argc, argv);
    const QString folder = QDir::homePath() + "/.CasparCG/Client";
    QDir().mkpath(folder);
    const QString path = folder + "/Database.s3db";
    const QString pristine = folder + "/pristine.s3db";

    QSqlDatabase database = QSqlDatabase::addDatabase("QSQLITE");
    database.setDatabaseName(path);
    database.open();
    DatabaseManager::getInstance().initialize();
    EventManager::getInstance().initialize();
    // No box on the serial port: the device stays disconnected, as on a desk
    // without one.
    GpiManager::getInstance().initialize();

    Recorder recorder;
    recorder.watch(&EventManager::getInstance(), "event");

    // Any message box or dialog a change brings up is read and closed.
    QTimer closer;
    QObject::connect(&closer, &QTimer::timeout, [&]() {
        QWidget* modal = QApplication::activeModalWidget();
        if (modal == nullptr || modal->property("oracleDialog").toBool())
            return;
        QString text = modal->windowTitle();
        if (QMessageBox* box = qobject_cast<QMessageBox*>(modal))
            text += ": " + box->text();
        modals << esc(plain(text));
        if (QDialog* d = qobject_cast<QDialog*>(modal))
            d->reject();
        else
            modal->close();
    });
    closer.start(20);

    auto openDialog = [&]() {
        SettingsDialog* dialog = new SettingsDialog(nullptr);
        dialog->setProperty("oracleDialog", true);
        recorder.watch(dialog, "dialog");
        return dialog;
    };

    // Item 278: every spin box with its settings, for oracle/number_fields.
    if (qEnvironmentVariableIsSet("SPIN_FIELDS"))
    {
        auto e = [](QString t) { return t.replace("\\", "\\\\").replace(" ", "\\u0020").replace("|", "\\u007c"); };
        SettingsDialog* dialog = openDialog();
        printf("# context | label | config | prefix | suffix | special | value | shown\n");
        for (const Input& in : inputsOf(dialog))
        {
            QAbstractSpinBox* box = qobject_cast<QAbstractSpinBox*>(in.widget);
            if (box == nullptr)
                continue;
            QString config;
            if (QSpinBox* sb = qobject_cast<QSpinBox*>(box))
                config = QString("int %1 %2 %3 | %4 | %5 | %6 | %7")
                             .arg(sb->minimum()).arg(sb->maximum()).arg(sb->singleStep())
                             .arg(e(sb->prefix()), e(sb->suffix()), e(sb->specialValueText())).arg(sb->value());
            else if (QDoubleSpinBox* d = qobject_cast<QDoubleSpinBox*>(box))
                config = QString("double %1 %2 %3 %4 | %5 | %6 | %7 | %8")
                             .arg(QString::number(d->minimum(), 'g', 17), QString::number(d->maximum(), 'g', 17),
                                  QString::number(d->singleStep(), 'g', 17)).arg(d->decimals())
                             .arg(e(d->prefix()), e(d->suffix()), e(d->specialValueText()), QString::number(d->value(), 'g', 17));
            const bool other = box->wrapping() || !box->keyboardTracking()
                || box->correctionMode() != QAbstractSpinBox::CorrectToPreviousValue || box->isGroupSeparatorShown()
                || box->isAccelerated();
            const QString context = "Settings " + in.section + " > " + in.part + " > " + in.group;
            printf("%s | %s | %s%s | %s\n", qPrintable(context), qPrintable(in.label), qPrintable(config),
                   other ? " | not the defaults" : "", qPrintable(e(box->text())));
        }
        return 0;
    }

    // OK pressed with nothing changed: what that alone writes is the baseline.
    {
        const auto before = dumpDatabase();
        SettingsDialog* dialog = openDialog();
        dialog->accept();
        QCoreApplication::processEvents();
        delete dialog;
        printf("# OK alone writes: %s\n", qPrintable(diff(before, dumpDatabase()).join(" ")));
    }
    // The database as it is now, put back before every change below.
    QFile::remove(pristine);
    {
        QSqlQuery copy;
        if (!copy.exec(QString("VACUUM INTO '%1'").arg(pristine)))
            qWarning("vacuum: %s", qPrintable(copy.lastError().text()));
    }

    SettingsDialog* first = openDialog();
    const QList<Input> listed = inputsOf(first);
    delete first;
    printf("# %lld inputs\n", (long long)listed.count());
    printf("# section | part | group | label | kind | key | change | writes | signals | message boxes | effects\n");

    for (int i = 0; i < listed.count(); i++)
    {
        restore(pristine);
        AppearanceSettings::load();
        MeterBallistics::setClipDb(-0.1);
        SheetCacheServer::getInstance().stop();
        qApp->setStyleSheet(QString());

        SettingsDialog* dialog = openDialog();
        const QList<Input> inputs = inputsOf(dialog);
        const Input in = inputs.value(i);
        const Input& expect = listed.at(i);
        const QString line = QString("%1 | %2 | %3 | %4 | %5 | %6")
                                 .arg(esc(expect.section), esc(expect.part), esc(expect.group), esc(expect.label), expect.kind, expect.key);
        if (in.widget == nullptr || in.label != expect.label)
        {
            printf("%s | moved\n", qPrintable(line));
            delete dialog;
            continue;
        }
        // On screen, as MainWindow's exec() has it: several slots write only
        // while the dialog is visible.
        dialog->show();
        QCoreApplication::processEvents();
        showPart(dialog, in);
        if (!in.widget->isVisibleTo(dialog))
        {
            printf("%s | hidden\n", qPrintable(line));
            delete dialog;
            continue;
        }
        if (!in.widget->isEnabled())
        {
            printf("%s | disabled\n", qPrintable(line));
            delete dialog;
            continue;
        }

        const auto before = dumpDatabase();
        const Probes was = probe();
        fired.clear();
        modals.clear();
        const QString what = change(in.widget);
        if (what.isEmpty())
        {
            printf("%s | unchanged\n", qPrintable(line));
            delete dialog;
            continue;
        }
        // Debounce timers and queued work run as they would before OK.
        for (int spin = 0; spin < 5; spin++)
            QCoreApplication::processEvents();
        dialog->accept();
        QCoreApplication::processEvents();
        QStringList signals_ = fired;
        signals_.removeAll("dialog:accepted");
        signals_.removeAll("dialog:finished");
        printf("%s | %s | %s | %s | %s | %s\n", qPrintable(line), qPrintable(what),
               qPrintable(diff(before, dumpDatabase()).join(" ")), qPrintable(signals_.join(" ")),
               qPrintable(modals.join(" ")), qPrintable(effects(was, probe()).join(" ")));
        fflush(stdout);
        delete dialog;
    }
    SheetCacheServer::getInstance().stop();
    return 0;
}
