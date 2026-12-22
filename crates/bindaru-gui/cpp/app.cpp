#include "bindaru-gui/cpp/app.h"
#include "bindaru-gui/cpp/uqwheel.h"

#include <QGuiApplication>
#include <QDir>
#include <QIcon>
#include <QLocalServer>
#include <QLocalSocket>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QVariant>
#include <QString>

void bindaru_describe_application(rust::Str version)
{
    QGuiApplication::setApplicationName(QStringLiteral("bindaru"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("bindaru"));
    QGuiApplication::setApplicationVersion(QString::fromUtf8(version.data(), static_cast<qsizetype>(version.size())));
    QGuiApplication::setDesktopFileName(QStringLiteral("bindaru"));
    // Without a desktop platform theme Qt has no icon theme; fall back to Breeze (Kirigami's own).
    if (QIcon::themeName().isEmpty())
        QIcon::setFallbackThemeName(QStringLiteral("breeze"));
    // The mouse wheel only scrolls: it never changes a drop-down box or number box the pointer
    // is over (uQ's uq-wheel kit).
    uqwheel::guardQuick();
}

bool bindaru_has_window()
{
    const auto windows = QGuiApplication::allWindows();
    for (QWindow *w : windows) {
        if (qobject_cast<QQuickWindow *>(w))
            return true;
    }
    return false;
}

namespace {
// The session's bindaru socket: in $XDG_RUNTIME_DIR, which only this user can reach. Empty when
// there is none, and then every start gets its own window, as before.
QString instanceSocket()
{
    const QString dir = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (dir.isEmpty() || !QDir::isAbsolutePath(dir) || !QDir(dir).exists())
        return {};
    return dir + QStringLiteral("/bindaru-gui.socket");
}

void bringForward()
{
    const auto windows = QGuiApplication::allWindows();
    for (QWindow *w : windows) {
        if (!qobject_cast<QQuickWindow *>(w))
            continue;
        if (w->windowState() & Qt::WindowMinimized)
            w->setWindowStates(w->windowStates() & ~Qt::WindowMinimized);
        w->show();
        w->raise();
        w->requestActivate();
    }
}

// `--remove NAME` from this start's arguments, when NAME is a name pacman allows; else empty.
QString removeRequest()
{
    const QStringList args = QCoreApplication::arguments();
    const qsizetype i = args.indexOf(QStringLiteral("--remove"));
    if (i < 1 || i + 1 >= args.size())
        return {};
    static const QRegularExpression valid(QStringLiteral("^[A-Za-z0-9@_+][A-Za-z0-9@._+-]{0,254}$"));
    const QString name = args.at(i + 1);
    return valid.match(name).hasMatch() ? name : QString();
}

// `--open FILE` from this start's arguments: an absolute .deb or .rpm path without control
// characters (backend.rs valid_open_path); else empty.
bool validOpenPath(const QString &p)
{
    static const QRegularExpression control(QStringLiteral("[\\x00-\\x1f\\x7f]"));
    const QString lower = p.toLower();
    return p.startsWith(QLatin1Char('/')) && p.size() <= 4096 && !control.match(p).hasMatch()
        && (lower.endsWith(QStringLiteral(".deb")) || lower.endsWith(QStringLiteral(".rpm")));
}

QString openRequest()
{
    const QStringList args = QCoreApplication::arguments();
    const qsizetype i = args.indexOf(QStringLiteral("--open"));
    if (i < 1 || i + 1 >= args.size())
        return {};
    return validOpenPath(args.at(i + 1)) ? args.at(i + 1) : QString();
}

// What to search for from this start's arguments (`--search TEXT…` or plain words, as
// backend.rs start_query reads them): one line, at most 64 characters; else empty.
QString searchRequest()
{
    QStringList rest = QCoreApplication::arguments().mid(1);
    if (!rest.isEmpty() && rest.first() == QStringLiteral("--search"))
        rest.removeFirst();
    else if (rest.isEmpty() || rest.first().startsWith(QLatin1Char('-')))
        return {};
    QString text = rest.join(QLatin1Char(' '));
    text.replace(QRegularExpression(QStringLiteral("[\\x00-\\x1f\\x7f]")), QStringLiteral(" "));
    return text.trimmed().left(64);
}

void callWindows(const char *method, const QString &arg)
{
    const auto windows = QGuiApplication::allWindows();
    for (QWindow *w : windows) {
        if (qobject_cast<QQuickWindow *>(w))
            QMetaObject::invokeMethod(w, method, Q_ARG(QVariant, QVariant(arg)));
    }
}

// A line from a later start: "show", "search TEXT" (the window looks for TEXT in every source),
// "remove NAME" (the window asks to remove NAME) or "open PATH" (a .deb or .rpm to look at).
void handleLine(const QByteArray &line)
{
    bringForward();
    const QString text = QString::fromUtf8(line).trimmed();
    if (text.startsWith(QStringLiteral("search "))) {
        const QString query = text.mid(7).trimmed().left(64);
        if (!query.isEmpty())
            callWindows("requestSearch", query);
        return;
    }
    if (text.startsWith(QStringLiteral("open "))) {
        const QString path = text.mid(5);
        if (validOpenPath(path))
            callWindows("requestOpen", path);
        return;
    }
    if (!text.startsWith(QStringLiteral("remove ")))
        return;
    const QString name = text.mid(7);
    static const QRegularExpression valid(QStringLiteral("^[A-Za-z0-9@_+][A-Za-z0-9@._+-]{0,254}$"));
    if (!valid.match(name).hasMatch())
        return;
    callWindows("requestRemove", name);
}
} // namespace

bool bindaru_forward_to_running()
{
    const QString path = instanceSocket();
    if (path.isEmpty())
        return false;
    {
        QLocalSocket probe;
        probe.connectToServer(path);
        if (probe.waitForConnected(1000)) {
            const QString remove = removeRequest();
            const QString search = searchRequest();
            const QString open = openRequest();
            if (!open.isEmpty())
                probe.write("open " + open.toUtf8() + "\n");
            else if (!remove.isEmpty())
                probe.write("remove " + remove.toUtf8() + "\n");
            else if (!search.isEmpty())
                probe.write("search " + search.toUtf8() + "\n");
            else
                probe.write("show\n");
            probe.waitForBytesWritten(1000);
            probe.disconnectFromServer();
            return true;
        }
    }
    // Nobody answered: a socket left by a copy that crashed is stale, so take it over.
    auto *server = new QLocalServer(qApp);
    server->setSocketOptions(QLocalServer::UserAccessOption);
    if (!server->listen(path)) {
        QLocalServer::removeServer(path);
        if (!server->listen(path)) {
            qWarning("[BINDARU-002] can't listen on %s (%s); a second start will open a second window",
                     qPrintable(path), qPrintable(server->errorString()));
            return false;
        }
    }
    QObject::connect(server, &QLocalServer::newConnection, server, [server] {
        while (QLocalSocket *peer = server->nextPendingConnection()) {
            QObject::connect(peer, &QLocalSocket::disconnected, peer, &QObject::deleteLater);
            auto drain = [peer] {
                while (peer->canReadLine())
                    handleLine(peer->readLine(4200));
            };
            QObject::connect(peer, &QLocalSocket::readyRead, peer, drain);
            drain();
        }
    });
    QObject::connect(qApp, &QCoreApplication::aboutToQuit, server, [server] { server->close(); });
    return false;
}
