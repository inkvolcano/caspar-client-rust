// Test doubles for the database and the live run sheet, so the sheets code can be
// compiled on its own. Settings come from the environment as CASPARCG_TEST_<Name>,
// exactly as tools/test-paths-stubs.cpp in the original does; devices come from
// CASPARCG_TEST_Devices as "name=templatePath;name2=templatePath2".
//
// LiveRunSheet is stubbed because the real one walks QWidgets; the oracle only
// needs it switched off, which is what the route checks first.

#include "DatabaseManager.h"
#include "LiveRunSheet.h"
#include "Models/ConfigurationModel.h"
#include "Models/DeviceModel.h"

#include <QtCore/QList>
#include <QtCore/QString>

DatabaseManager& DatabaseManager::getInstance()
{
    static char storage[sizeof(void*)] = { 0 };
    return *reinterpret_cast<DatabaseManager*>(storage);
}

ConfigurationModel DatabaseManager::getConfigurationByName(const QString& name)
{
    QString value = qEnvironmentVariable(("CASPARCG_TEST_" + name).toUtf8().constData());
    return ConfigurationModel(0, name, value);
}

static QList<DeviceModel> devicesFromEnvironment()
{
    QList<DeviceModel> devices;
    const QString raw = qEnvironmentVariable("CASPARCG_TEST_Devices");
    for (const QString& entry : raw.split(';', Qt::SkipEmptyParts))
    {
        const int eq = entry.indexOf('=');
        if (eq <= 0)
            continue;
        devices << DeviceModel(0, entry.left(eq), QString(), 0, QString(), QString(), QString(), QString(), QString(),
                               0, QString(), 0, 0, entry.mid(eq + 1));
    }
    return devices;
}

QList<DeviceModel> DatabaseManager::getDevice()
{
    return devicesFromEnvironment();
}

void DatabaseManager::updateConfiguration(const ConfigurationModel& configuration)
{
    qputenv(("CASPARCG_TEST_" + configuration.getName()).toUtf8().constData(), configuration.getValue().toUtf8());
}

DeviceModel DatabaseManager::getDeviceByName(const QString& name)
{
    for (const DeviceModel& device : devicesFromEnvironment())
        if (device.getName() == name)
            return device;

    return DeviceModel(0, QString(), QString(), 0, QString(), QString(), QString(),
                       QString(), QString(), 0, QString(), 0, 0);
}

LiveRunSheet& LiveRunSheet::getInstance()
{
    static LiveRunSheet* instance = new LiveRunSheet();
    return *instance;
}

bool LiveRunSheet::isEnabled()
{
    return false;
}

QByteArray LiveRunSheet::page()
{
    return QByteArray();
}

QByteArray LiveRunSheet::snapshot()
{
    return QByteArray();
}
