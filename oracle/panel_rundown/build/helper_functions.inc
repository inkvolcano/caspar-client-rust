    inline QString badgeText(int channel, int videolayer)
    {
        if (videolayer > 0)
            return QString("%1-%2").arg(channel).arg(videolayer);
        return QString::number(channel);
    }
    inline QColor channelColor(int channel)
    {
        return QColor::fromHslF(ChannelColor::hue(channel) / 360.0, ChannelColor::saturation(), ChannelColor::lightness());
    }
    inline QColor activeColor(int channel)
    {
        // Use custom active indicator color if configured, otherwise derive from channel.
        const QString& val = ColorCache::activeIndicator();
        QColor custom(val);
        if (custom.isValid() && !val.isEmpty() && custom.alpha() > 0)
            return custom;
        return QColor::fromHslF(ChannelColor::hue(channel) / 360.0, ChannelColor::activeSaturation(), ChannelColor::activeLightness());
    }
    inline QString formatTimecode(double seconds)
    {
        if (seconds <= 0)
            return QString();

        int totalSeconds = static_cast<int>(seconds);
        int h = totalSeconds / 3600;
        int m = (totalSeconds % 3600) / 60;
        int s = totalSeconds % 60;
        return QString("%1:%2:%3")
            .arg(h, 2, 10, QChar('0'))
            .arg(m, 2, 10, QChar('0'))
            .arg(s, 2, 10, QChar('0'));
    }
    inline QString humanReadableDuration(double seconds)
    {
        if (seconds <= 0)
            return QString();

        if (seconds < 1.0)
            return QString("%1s").arg(seconds, 0, 'f', 1);

        int totalSeconds = static_cast<int>(seconds);
        int hours = totalSeconds / 3600;
        int minutes = (totalSeconds % 3600) / 60;
        int secs = totalSeconds % 60;

        if (hours > 0)
            return QString("%1h%2m").arg(hours).arg(minutes);
        if (minutes > 0)
            return QString("%1m%2s").arg(minutes).arg(secs);
        return QString("%1s").arg(secs);
    }
    inline QString formatSeconds(double seconds)
    {
        if (seconds <= 0)
            return QString();

        QString format = getDurationFormat();
        if (format == "Timecode")
            return formatTimecode(seconds);
        return humanReadableDuration(seconds);
    }
    inline QString formatDelay(int value, const QString& /*delayType*/, double fps = 0)
    {
        if (value <= 0)
            return QString::fromUtf8("\xe2\x8f\xb3 0");

        QString unit = getDelayUnit();
        double seconds = 0;
        if (unit == Output::DEFAULT_DELAY_IN_MILLISECONDS)
            seconds = value / 1000.0;
        else
        {
            if (fps <= 0) fps = 50.0;
            seconds = value / fps;
        }

        QString readable = formatSeconds(seconds);
        return readable.isEmpty() ? QString::fromUtf8("\xe2\x8f\xb3 0") : QString::fromUtf8("\xe2\x8f\xb3 %1").arg(readable);
    }
    inline QString formatDuration(int value, double fps = 0)
    {
        if (value <= 0)
            return QString::fromUtf8("\xe2\x8f\xb1 -");

        QString unit = getDurationUnit();
        double seconds = 0;
        if (unit == Output::DEFAULT_DELAY_IN_MILLISECONDS)
            seconds = value / 1000.0;
        else
        {
            if (fps <= 0) fps = 50.0;
            seconds = value / fps;
        }

        QString readable = formatSeconds(seconds);
        return readable.isEmpty() ? QString::fromUtf8("\xe2\x8f\xb1 -") : QString::fromUtf8("\xe2\x8f\xb1 %1").arg(readable);
    }
    inline double timecodeToSeconds(const QString& timecode)
    {
        // Parse "hh:mm:ss:ff" or "hh:mm:ss.ff" format. The pattern is compiled once
        // rather than on every call (every row load, every device check).
        static const QRegularExpression separators("[:.;]");
        QStringList parts = timecode.split(separators);
        if (parts.count() < 3)
            return 0;
        return parts[0].toDouble() * 3600 + parts[1].toDouble() * 60 + parts[2].toDouble();
    }
