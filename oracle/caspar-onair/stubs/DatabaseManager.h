// Stand-in for the client's DatabaseManager: only the two settings
// ItemScheduler reads, held in memory so the oracle needs no SQLite file.
#pragma once

#include <QtCore/QHash>
#include <QtCore/QString>

class ConfigurationStub
{
    public:
        explicit ConfigurationStub(const QString& value) : value(value) {}
        QString getValue() const { return this->value; }

    private:
        QString value;
};

class DatabaseManager
{
    public:
        static DatabaseManager& getInstance()
        {
            static DatabaseManager instance;
            return instance;
        }

        ConfigurationStub getConfigurationByName(const QString& name) const
        {
            return ConfigurationStub(this->values.value(name));
        }

        QHash<QString, QString> values;
};
