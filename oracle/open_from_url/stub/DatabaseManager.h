#pragma once
// Stand-in for the client's DatabaseManager: the dialog only reads the
// RundownRepository setting, which the oracle sets per case.
#include <QtCore/QString>

class ConfigurationModel
{
    public:
        explicit ConfigurationModel(const QString& value) : value(value) {}
        QString getValue() const { return value; }
    private:
        QString value;
};

class DatabaseManager
{
    public:
        static DatabaseManager& getInstance() { static DatabaseManager instance; return instance; }
        ConfigurationModel getConfigurationByName(const QString& name) const
        {
            Q_UNUSED(name);
            return ConfigurationModel(repositoryUrl);
        }
        QString repositoryUrl;
};
