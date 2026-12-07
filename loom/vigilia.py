"""Canal opcional do Vigília. A janela continua sendo o único cliente do núcleo do Loom."""
import fcntl
import json
import os
from pathlib import Path
import secrets
import socket
import stat
import struct
import time

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtNetwork import QLocalServer, QLocalSocket


class ControleDaJanela(QObject):
    pedido = Signal(str)

    def __init__(self, parent, runtime=None):
        super().__init__(parent)
        self.servidor = QLocalServer(self)
        self.servidor.setSocketOptions(QLocalServer.UserAccessOption)
        self.pendentes = {}
        self.trava = None
        base = Path(runtime or os.environ.get('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
        if not base.is_absolute() or base.stat().st_uid != os.getuid() or base.stat().st_mode & 0o077:
            return
        pasta = base / 'loom-vigilia'
        pasta.mkdir(mode=0o700, exist_ok=True)
        dados = pasta.lstat()
        if not stat.S_ISDIR(dados.st_mode) or dados.st_uid != os.getuid() or dados.st_mode & 0o077:
            return
        self.trava = os.fdopen(os.open(pasta / 'trava', os.O_NOFOLLOW | os.O_CREAT | os.O_WRONLY, 0o600), 'wb')
        try:
            fcntl.flock(self.trava.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            self.trava.close()
            return
        nome = pasta / 'controle.sock'
        if nome.exists() and stat.S_ISSOCK(nome.lstat().st_mode) and nome.lstat().st_uid == os.getuid():
            nome.unlink()
        if self.servidor.listen(str(nome)):
            os.chmod(nome, 0o600)
            self.servidor.newConnection.connect(self._receber)

    def _receber(self):
        while self.servidor.hasPendingConnections():
            cliente = self.servidor.nextPendingConnection()
            cliente.setParent(self)
            with socket.fromfd(cliente.socketDescriptor(), socket.AF_UNIX, socket.SOCK_STREAM) as canal:
                _, uid, _ = struct.unpack('3i', canal.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
            if uid != os.getuid() or len(self.pendentes) >= 12:
                cliente.abort()
                cliente.deleteLater()
                continue
            chave = secrets.token_hex(16)
            self.pendentes[chave] = cliente
            cliente.setReadBufferSize(65537)
            cliente.readyRead.connect(lambda k=chave: self._ler(k))
            cliente.disconnected.connect(lambda k=chave, c=cliente: (self.pendentes.pop(k, None), c.deleteLater()))
            QTimer.singleShot(3500, cliente, lambda k=chave: self._expirar(k))
            self._ler(chave)

    def _expirar(self, chave):
        cliente = self.pendentes.pop(chave, None)
        if cliente is not None:
            cliente.abort()

    def _ler(self, chave):
        cliente = self.pendentes.get(chave)
        if cliente is None or cliente.property('leu'):
            return
        if cliente.bytesAvailable() > 65536:
            cliente.abort()
            return
        if not cliente.canReadLine():
            return
        cliente.setProperty('leu', True)
        try:
            pedido = json.loads(bytes(cliente.readLine()))
            if not isinstance(pedido, dict) or pedido.get('action') not in ('list','send','settings'):
                raise ValueError()
        except (ValueError, UnicodeError, RecursionError):
            self.responder(chave, '{"ok":false}')
            return
        pedido.update(request=chave, deadline=int(time.time()*1000) + 2800)
        self.pedido.emit(json.dumps(pedido, ensure_ascii=True))

    def responder(self, chave, resposta):
        cliente = self.pendentes.pop(chave, None)
        if cliente is None or cliente.state() != QLocalSocket.ConnectedState:
            return
        data = resposta.encode('utf-8')
        if len(data) > 62000 or b'\n' in data:
            data = b'{"ok":false}'
        cliente.write(data + b'\n')
        cliente.disconnectFromServer()
