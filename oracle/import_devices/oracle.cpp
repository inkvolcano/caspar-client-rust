// What ImportDeviceDialog::setImportFile (src/Widgets/ImportDeviceDialog.cpp,
// lines 23-63 at the pinned commit) makes of a CasparCG.xml export: the same
// QTextStream UTF-8 read, boost::property_tree::read_xml into a wptree,
// get_child(L"servers") and parseData on every child. The original does not
// catch what read_xml or get_child throw; this prints what() instead.
//
// Reads cases from argv[1] (one hex-encoded file per line) and writes, per
// case: the hex input, a tab, then "ERR <what()>" or one "|"-joined field list
// per server (name, address, port.toInt(), username, password, description,
// shadow, previewChannel.toInt(), lockedChannel.toInt()), servers joined by
// " ;; ". Built and run by build.sh.

#include <QtCore/QByteArray>
#include <QtCore/QFile>
#include <QtCore/QString>
#include <QtCore/QStringList>
#include <QtCore/QTextStream>

#include <boost/property_tree/ptree.hpp>
#include <boost/property_tree/xml_parser.hpp>

#include <cstdio>
#include <sstream>

static QString parseData(boost::property_tree::wptree& pt)
{
    QString name = QString::fromStdWString(pt.get(L"name", L""));
    QString address = QString::fromStdWString(pt.get(L"address", L""));
    QString port = QString::fromStdWString(pt.get(L"port", L"5250"));
    QString username = QString::fromStdWString(pt.get(L"username", L""));
    QString password = QString::fromStdWString(pt.get(L"password", L""));
    QString description = QString::fromStdWString(pt.get(L"description", L""));
    QString shadow = QString::fromStdWString(pt.get(L"shadow", L"No"));
    QString previewChannel = QString::fromStdWString(pt.get(L"previewchannel", L"0"));
    QString lockedChannel = QString::fromStdWString(pt.get(L"lockedchannel", L"0"));
    return QStringList{ name, address, QString::number(port.toInt()), username, password, description, shadow,
                        QString::number(previewChannel.toInt()), QString::number(lockedChannel.toInt()) }
        .join("|");
}

int main(int argc, char** argv)
{
    QFile cases(argv[1]);
    if (!cases.open(QFile::ReadOnly))
        return 1;
    while (!cases.atEnd())
    {
        const QByteArray hex = cases.readLine().trimmed();
        const QByteArray bytes = QByteArray::fromHex(hex);
        // Through a file, opened as setImportFile opens it: QFile in Text
        // mode, then QTextStream as UTF-8.
        {
            QFile out(QStringLiteral("case.xml"));
            out.open(QFile::WriteOnly | QFile::Truncate);
            out.write(bytes);
        }
        QFile file(QStringLiteral("case.xml"));
        file.open(QFile::ReadOnly | QIODevice::Text);
        QTextStream stream(&file);
        stream.setEncoding(QStringConverter::Utf8);
        std::wstringstream wstringstream;
        wstringstream << stream.readAll().toStdWString();

        QString out;
        try
        {
            boost::property_tree::wptree pt;
            boost::property_tree::xml_parser::read_xml(wstringstream, pt);
            QStringList servers;
            for (boost::property_tree::wptree::value_type& parentValue : pt.get_child(L"servers"))
                servers << parseData(parentValue.second);
            out = servers.join(" ;; ");
        }
        catch (const std::exception& e)
        {
            out = QString("ERR ") + QString::fromLocal8Bit(e.what());
        }
        std::printf("%s\t%s\n", hex.constData(), out.toUtf8().toHex().constData());
    }
    return 0;
}
