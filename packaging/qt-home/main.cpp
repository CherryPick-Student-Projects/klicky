#include <QAudioDevice>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMediaDevices>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QStandardPaths>
#include <QTimer>
#include <QVariantList>
#include <limits>
#include <utility>

class Home : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString playback MEMBER playback NOTIFY changed)
    Q_PROPERTY(QString output MEMBER output NOTIFY changed)
    Q_PROPERTY(QString pack MEMBER pack NOTIFY changed)
    Q_PROPERTY(QString notice MEMBER notice NOTIFY changed)
    Q_PROPERTY(bool confirmed MEMBER confirmed NOTIFY changed)
    Q_PROPERTY(bool paused MEMBER paused NOTIFY changed)
    Q_PROPERTY(bool writing MEMBER writing NOTIFY changed)
    Q_PROPERTY(bool outputAvailable MEMBER outputAvailable NOTIFY changed)
    Q_PROPERTY(bool canRetry MEMBER canRetry NOTIFY changed)
    Q_PROPERTY(bool canChooseOutput MEMBER canChooseOutput NOTIFY changed)
    Q_PROPERTY(QVariantList outputs MEMBER outputs NOTIFY changed)
    Q_PROPERTY(bool outputsReady MEMBER outputsReady NOTIFY changed)
    Q_PROPERTY(QString outputKey MEMBER outputKey NOTIFY changed)
    Q_PROPERTY(QString previewEndpoint MEMBER previewEndpoint NOTIFY changed)
    Q_PROPERTY(int volume MEMBER volume NOTIFY changed)
    Q_PROPERTY(double volumeLevel MEMBER volumeLevel NOTIFY changed)
public:
    explicit Home(QString executable) : executable(std::move(executable)) {
        timeout.setSingleShot(true);
        connect(&timeout, &QTimer::timeout, this, [this] {
            timedOut = true;
            process.kill();
        });
        connect(&process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
            complete(code == 0 && status == QProcess::NormalExit);
        });
        connect(&process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
            if (error == QProcess::FailedToStart) complete(false);
        });
        connect(&poll, &QTimer::timeout, this, &Home::refresh);
#ifdef Q_OS_WIN
        process.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *args) {
            // CREATE_NO_WINDOW keeps the console CLI from interrupting window focus.
            args->flags |= 0x08000000;
        });
#endif
    }

    Q_INVOKABLE QVariant previewDevice() const {
        if (previewEndpoint.isEmpty() || writing) return {};
        const auto id = previewEndpoint.toUtf8();
        for (const auto &device : QMediaDevices::audioOutputs()) {
            if (device.id() == id) return QVariant::fromValue(device);
        }
        return {};
    }

public slots:
    void setVisible(bool visible) {
        if (visible) {
            refresh();
            poll.start(2500);
        } else {
            poll.stop();
        }
    }

    void refresh() {
        if (stage == Stage::Idle) readPlayback();
    }

    void togglePause() {
        if (confirmed) request({paused ? "resume" : "pause"});
    }

    void listOutputs() {
        if (!confirmed || !canChooseOutput || writing || stage == Stage::Outputs) return;
        outputsReady = false;
        if (stage == Stage::Idle) begin(Stage::Outputs, {"audio", "outputs"});
        else outputsRequested = true;
        emit changed();
    }

    void selectOutput(int index) {
        if (!confirmed || !canChooseOutput || !outputsReady || index < 0 || index >= outputs.size()) return;
        const auto device = outputs.at(index).toMap();
        const auto key = device.value("key").toString();
        if (key == outputKey) return;
        if (key.isEmpty()) {
            request({"audio", "follow-default"});
        } else {
            auto backend = device.value("backend").toString();
            request({"audio", "select", "--backend", backend.replace('_', '-'),
                     "--id", device.value("id").toString()});
        }
    }

    void retryOutput() {
        if (confirmed && canRetry && !outputAvailable) request({"audio", "retry"});
    }

    void toggleMute() {
        if (confirmed) writeVolume(volumeLevel == 0 ? previousAudibleVolume : 0);
    }

    void setVolume(int value) {
        if (confirmed && value >= 0 && value <= 100)
            writeVolume(value / 100.0);
    }

signals:
    void changed();

private:
    enum class Stage { Idle, Playback, Audio, Outputs, Write };
    Stage stage = Stage::Idle;
    QString playback = tr("Checking engine");
    QString output = tr("Awaiting confirmed output");
    QString pack;
    QString notice;
    bool confirmed = false, paused = false, writing = false;
    bool outputAvailable = false, canRetry = false;
    bool canChooseOutput = false, outputsRequested = false, outputsReady = false;
    QVariantList outputs = {QVariantMap{{"name", tr("System default")}, {"key", QString()}}};
    QString outputKey;
    QString previewEndpoint;
    QString lastOutput;
    int volume = 0;
    double volumeLevel = 0;
    double previousAudibleVolume = 0.55;
    QString executable;
    QProcess process;
    QTimer timeout, poll;
    QStringList pending;
    QJsonObject snapshot;
    QString writeFailure;
    bool timedOut = false;

    void begin(Stage next, const QStringList &arguments) {
        stage = next;
        timedOut = false;
        timeout.start(4500);
        process.start(executable, arguments, QIODevice::ReadOnly);
    }

    void readPlayback() {
#ifdef Q_OS_WIN
        begin(Stage::Playback, {"diagnostics"});
#else
        begin(Stage::Playback, {"status", "--json"});
#endif
    }

    void writeVolume(double value) {
        request({"volume", QString::number(value, 'g', std::numeric_limits<double>::max_digits10)});
    }

    void request(const QStringList &arguments) {
        if (writing) return;
        writing = true;
        pending = arguments;
        notice = tr("Applying change");
        emit changed();
        if (stage == Stage::Idle) sendPending();
    }

    void sendPending() {
        const auto args = std::exchange(pending, {});
        begin(Stage::Write, args);
    }

    void unavailable(QString reason) {
        confirmed = false;
        writing = false;
        pending.clear();
        playback = tr("Engine state unavailable");
        outputAvailable = false;
        previewEndpoint.clear();
        canRetry = false;
        canChooseOutput = false;
        outputsRequested = false;
        outputsReady = false;
        output = lastOutput.isEmpty() ? tr("Output unconfirmed")
                                     : tr("Last confirmed: %1").arg(lastOutput);
        pack.clear();
        notice = writeFailure.isEmpty() ? reason : writeFailure + " " + reason;
        writeFailure.clear();
        emit changed();
    }

    void complete(bool success) {
        timeout.stop();
        const auto previous = std::exchange(stage, Stage::Idle);
        if (previous == Stage::Idle) return;
        const auto bytes = process.readAllStandardOutput();
        process.readAllStandardError();
        if (previous == Stage::Outputs) {
            const auto data = QJsonDocument::fromJson(bytes).object();
            if (success && !timedOut && bytes.size() <= 64 * 1024 && data["schema_version"].toInt() == 1
                && data["devices"].isArray() && data["devices"].toArray().size() <= 64) {
                QVariantList list = {QVariantMap{{"name", tr("System default")}, {"key", QString()}}};
                for (const auto entry : data["devices"].toArray()) {
                    const auto device = entry.toObject();
                    const auto backend = device["backend"].toString();
                    const auto id = device["id"].toString();
                    const auto name = device["name"].toString();
                    if (!backend.isEmpty() && !id.isEmpty())
                        list.append(QVariantMap{{"name", name.isEmpty() ? id : name}, {"key", backend + ":" + id},
                                                {"backend", backend}, {"id", id}});
                }
                outputs = list;
                outputsReady = true;
                notice.clear();
            } else {
                notice = tr("Could not list audio outputs. Try opening the picker again.");
            }
            if (!pending.isEmpty()) sendPending();
            emit changed();
            return;
        }
        if (previous == Stage::Write) {
            writeFailure = success ? QString() : timedOut
                ? tr("The change timed out. Review the confirmed state before retrying.")
                : tr("The engine did not accept the change.");
            readPlayback();
            return;
        }
        if (!success || timedOut || bytes.size() > 64 * 1024) {
            unavailable(tr("Check that Klicky is running, then refresh."));
            return;
        }
        const auto data = QJsonDocument::fromJson(bytes).object();
        if (previous == Stage::Playback) {
#ifdef Q_OS_WIN
            snapshot = data["snapshot"].toObject();
            if (data["process_id"].toInt() <= 0 || snapshot["state"] == "failed"
                || snapshot["state"] == "stopping") {
#else
            snapshot = data;
            if (data["schema_version"].toInt() != 1 || !data["running"].toBool()) {
#endif
                unavailable(tr("Start Klicky with your existing desktop controls."));
                return;
            }
            begin(Stage::Audio, {"audio", "status"});
            return;
        }
        const auto level = snapshot["volume"];
        const auto policy = data["requested"].toObject();
        const auto mode = policy["mode"].toString();
        const bool knownPolicy = mode == "system_default"
            || (mode == "device" && !policy["backend"].toString().isEmpty()
                && !policy["id"].toString().isEmpty());
        if (!knownPolicy) {
            unavailable(tr("Audio output policy is not confirmed yet."));
            return;
        }
        const auto availability = data["availability"].toString();
        const auto pausedValue = data["manual_paused"];
        if (!level.isDouble() || level.toDouble() < 0 || level.toDouble() > 1
            || !pausedValue.isBool() || data["schema_version"].toInt() != 1
            || !snapshot["sound_pack"].isString()
            || !QStringList{"initializing", "available", "unavailable", "recovering", "inactive"}.contains(availability)) {
            unavailable(tr("Klicky returned an unsupported status."));
            return;
        }
#ifndef Q_OS_WIN
        if (snapshot["paused"] != pausedValue) {
            unavailable(tr("Playback changed during refresh. Refresh to confirm."));
            return;
        }
#endif
        paused = pausedValue.toBool();
        volumeLevel = level.toDouble();
        volume = qRound(volumeLevel * 100);
        if (volumeLevel > 0) previousAudibleVolume = volumeLevel;
        outputAvailable = availability == "available";
        canRetry = data["can_retry"].toBool();
        canChooseOutput = data["can_select"].toBool() && data["can_enumerate"].toBool();
        outputKey = policy["mode"] == "device"
                    ? policy["backend"].toString() + ":" + policy["id"].toString() : QString();
        playback = paused ? tr("Paused") : volumeLevel == 0 ? tr("Muted") : tr("Playback enabled");
        pack = snapshot["sound_pack"].toString();
        const auto active = data["active"].toObject();
        const auto endpoint = active["name"].toString();
#ifdef Q_OS_WIN
        previewEndpoint = outputAvailable && active["backend"] == "wasapi"
                          ? active["id"].toString() : QString();
#endif
        if (outputAvailable) {
            output = endpoint.isEmpty() ? tr("Available. Device name unavailable.") : endpoint;
            lastOutput = output;
        }
        else if (availability == "recovering" || availability == "initializing")
            output = tr("Waiting for output");
        else
            output = availability == "inactive" ? tr("Output inactive") : tr("Selected output unavailable");
        if (policy["mode"] == "system_default") output += tr(" · Follow system default");
        if (!outputAvailable && !lastOutput.isEmpty())
            output += "\n" + tr("Last confirmed: %1").arg(lastOutput);
        confirmed = true;
        if (!pending.isEmpty()) {
            sendPending();
        } else {
            writing = false;
            notice = std::exchange(writeFailure, {});
            if (std::exchange(outputsRequested, false) && canChooseOutput)
                begin(Stage::Outputs, {"audio", "outputs"});
        }
        emit changed();
    }
};

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName("Klicky Home");
    QQuickStyle::setStyle("Basic");
#ifdef Q_OS_WIN
    // Home uses basic controls and static artwork. Avoid allocating a GPU scene
    // graph by default, while honoring explicitly selected Qt backends.
    if (qEnvironmentVariableIsEmpty("QT_QUICK_BACKEND")
        && qEnvironmentVariableIsEmpty("QMLSCENE_DEVICE")
        && qEnvironmentVariableIsEmpty("QSG_RHI_BACKEND"))
        QQuickWindow::setSceneGraphBackend("software");
#endif

    QCommandLineParser parser;
    parser.setApplicationDescription("Optional Klicky playback window");
    parser.addHelpOption();
    const QCommandLineOption cli({"c", "cli"}, "Absolute path to the Klicky CLI.", "path");
    parser.addOption(cli);
    parser.process(app);
    const auto path = parser.isSet(cli) ? parser.value(cli) : QStandardPaths::findExecutable("klicky");
    if (!QFileInfo(path).isAbsolute() || !QFileInfo(path).isExecutable())
        qWarning("Klicky CLI unavailable. Put it on PATH or pass --cli with an absolute path.");
    Home home(QFileInfo(path).isAbsolute() && QFileInfo(path).isExecutable() ? path : QString());
    // Overlap the first CLI process launch with QML construction.
    home.refresh();
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("home", &home);
    engine.load(QUrl("qrc:/KlickyHome/Home.qml"));
    return engine.rootObjects().isEmpty() ? 1 : app.exec();
}

#include "main.moc"
