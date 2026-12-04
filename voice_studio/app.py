"""Development desktop UI. All Colab operations run outside the GUI thread."""
import os
import sys
import shutil
from pathlib import Path

from PySide6.QtCore import QObject, QThread, Signal, QUrl, Qt, QLockFile, QStandardPaths, Slot
from PySide6.QtMultimedia import QMediaPlayer, QAudioOutput
from PySide6.QtWidgets import (
    QApplication, QMainWindow, QWidget, QVBoxLayout, QHBoxLayout, QLabel,
    QPushButton, QComboBox, QPlainTextEdit, QLineEdit, QCheckBox, QFileDialog,
    QMessageBox, QListWidget, QListWidgetItem, QTabWidget, QDoubleSpinBox,
    QProgressBar, QSlider, QInputDialog,
)
from .colab import Colab
from .library import Library

PRESETS = [("Tự động", "auto"), ("Nữ dịu", "female-soft"), ("Nữ sáng", "female-bright"),
           ("Nam ấm", "male-warm"), ("Nam rõ", "male-clear")]

STYLE = """
QWidget { background:#101114; color:#e8e8ed; font-size:14px; }
QLabel#heading { font-size:27px; font-weight:700; }
QLabel#muted { color:#9699a5; }
QPushButton { background:#272931; border:1px solid #363946; padding:10px 15px; border-radius:8px; }
QPushButton:hover { background:#353847; }
QPushButton:disabled { color:#777984; }
QPushButton#primary { background:#7655d6; border:0; color:white; font-weight:600; }
QPlainTextEdit,QLineEdit,QComboBox,QDoubleSpinBox,QListWidget { background:#181a20; border:1px solid #30323c; border-radius:8px; padding:8px; }
QTabBar::tab { background:#181a20; padding:12px 22px; }
QTabBar::tab:selected { color:#c8b5ff; border-bottom:2px solid #a78bfa; }
QTabWidget::pane { border:0; }
QProgressBar { border:0; background:#24262d; border-radius:4px; }
QProgressBar::chunk { background:#a78bfa; }
"""

class Worker(QObject):
    done = Signal(object)
    failed = Signal(str)
    finished = Signal()
    def __init__(self, fn):
        super().__init__()
        self.fn = fn
    def run(self):
        try:
            self.done.emit(self.fn())
        except Exception as exc:
            self.failed.emit(str(exc))
        finally:
            self.finished.emit()

class Window(QMainWindow):
    def __init__(self, root):
        super().__init__()
        self.setWindowTitle("Voice Studio")
        self.resize(1000, 720)
        self.root = Path(root)
        self.cloud = Colab(root)
        self.library = Library(root)
        self.thread = None
        self.worker = None
        self.on_success = None
        self.reference = None
        self.current_output = None
        self.player = QMediaPlayer(self)
        self.audio = QAudioOutput(self)
        self.player.setAudioOutput(self.audio)

        widget = QWidget()
        self.setCentralWidget(widget)
        outer = QVBoxLayout(widget)
        outer.setContentsMargins(28,24,28,24)
        outer.setSpacing(14)
        header = QHBoxLayout()
        title = QLabel("Voice Studio")
        title.setObjectName("heading")
        header.addWidget(title)
        header.addStretch()
        self.gpu_status = QLabel()
        header.addWidget(self.gpu_status)
        self.toggle = QPushButton()
        self.toggle.clicked.connect(self.toggle_gpu)
        header.addWidget(self.toggle)
        outer.addLayout(header)
        self.tabs = QTabWidget()
        outer.addWidget(self.tabs, 1)
        self.make_studio()
        self.make_library()
        self.make_history()
        self.make_settings()
        self.notice = QLabel("Sẵn sàng. Bật T4 khi cần tạo âm thanh.")
        self.notice.setWordWrap(True)
        self.notice.setObjectName("muted")
        outer.addWidget(self.notice)
        self.progress = QProgressBar()
        self.progress.setRange(0,0)
        self.progress.setTextVisible(False)
        self.progress.hide()
        outer.addWidget(self.progress)
        self.refresh_voices()
        self.refresh_history()
        self.refresh_gpu()

    def page(self, title):
        page = QWidget()
        lay = QVBoxLayout(page)
        lay.setSpacing(12)
        self.tabs.addTab(page, title)
        return lay

    def make_studio(self):
        lay = self.page("Studio")
        lay.addWidget(QLabel("Văn bản tiếng Việt"))
        self.text = QPlainTextEdit()
        self.text.setPlaceholderText("Nhập văn bản cần tạo giọng nói…")
        lay.addWidget(self.text, 1)
        controls = QHBoxLayout()
        self.voice = QComboBox()
        self.quality = QComboBox()
        for name, steps in [("Nhanh",16),("Cân bằng",32),("Thử nghiệm chất lượng cao",48)]:
            self.quality.addItem(name,steps)
        self.quality.setCurrentIndex(1)
        self.speed = QDoubleSpinBox()
        self.speed.setRange(.5,2)
        self.speed.setSingleStep(.1)
        self.speed.setValue(1)
        for label, control in [("Giọng",self.voice),("Chất lượng",self.quality),("Tốc độ",self.speed)]:
            controls.addWidget(QLabel(label))
            controls.addWidget(control, 1)
        lay.addLayout(controls)
        self.generate_btn = QPushButton("Tạo giọng nói")
        self.generate_btn.setObjectName("primary")
        self.generate_btn.clicked.connect(self.generate)
        lay.addWidget(self.generate_btn)
        playback = QHBoxLayout()
        self.play = QPushButton("Phát / tạm dừng")
        self.play.clicked.connect(self.play_pause)
        self.seek = QSlider(Qt.Orientation.Horizontal)
        self.seek.setRange(0,0)
        self.seek.sliderMoved.connect(self.player.setPosition)
        self.player.durationChanged.connect(lambda d:self.seek.setRange(0,d))
        self.player.positionChanged.connect(self.seek.setValue)
        self.export = QPushButton("Lưu WAV")
        self.export.clicked.connect(self.export_audio)
        playback.addWidget(self.play)
        playback.addWidget(self.seek,1)
        playback.addWidget(self.export)
        lay.addLayout(playback)

    def make_library(self):
        lay = self.page("Giọng nói")
        lay.addWidget(QLabel("Giọng tùy chỉnh — chỉ dùng giọng của bạn hoặc bản ghi đã được cho phép."))
        self.voice_list = QListWidget()
        lay.addWidget(self.voice_list,1)
        self.name = QLineEdit()
        self.name.setPlaceholderText("Tên giọng")
        lay.addWidget(self.name)
        self.transcript = QLineEdit()
        self.transcript.setPlaceholderText("Lời nói trong audio mẫu (không bắt buộc)")
        lay.addWidget(self.transcript)
        self.file_btn = QPushButton("Chọn audio mẫu…")
        self.file_btn.clicked.connect(self.choose_reference)
        lay.addWidget(self.file_btn)
        self.consent = QCheckBox("Tôi là chủ giọng hoặc đã được cho phép sử dụng giọng này.")
        lay.addWidget(self.consent)
        buttons = QHBoxLayout()
        self.add = QPushButton("Thêm vào thư viện")
        self.add.clicked.connect(self.add_voice)
        self.remove = QPushButton("Xóa giọng")
        self.remove.clicked.connect(self.delete_voice)
        buttons.addWidget(self.add)
        buttons.addWidget(self.remove)
        lay.addLayout(buttons)

    def make_history(self):
        lay = self.page("Lịch sử")
        self.history = QListWidget()
        lay.addWidget(self.history,1)
        self.history.itemDoubleClicked.connect(self.load_history)
        row = QHBoxLayout()
        load = QPushButton("Mở bản ghi")
        load.clicked.connect(lambda:self.load_history(self.history.currentItem()))
        self.delete_record = QPushButton("Xóa bản ghi")
        self.delete_record.clicked.connect(self.delete_history)
        row.addWidget(load)
        row.addWidget(self.delete_record)
        lay.addLayout(row)

    def make_settings(self):
        lay = self.page("GPU")
        lay.addWidget(QLabel("Google Colab • NVIDIA T4 • Chỉ bật thủ công"))
        self.details = QPlainTextEdit()
        self.details.setReadOnly(True)
        lay.addWidget(self.details,1)
        row = QHBoxLayout()
        self.status_btn = QPushButton("Kiểm tra session")
        self.status_btn.clicked.connect(lambda:self.task("Kiểm tra GPU…",self.cloud.status,self.details.setPlainText))
        self.usage_btn = QPushButton("Kiểm tra CU")
        self.usage_btn.clicked.connect(lambda:self.task("Kiểm tra CU…",self.cloud.usage,self.details.setPlainText))
        row.addWidget(self.status_btn)
        row.addWidget(self.usage_btn)
        lay.addLayout(row)
        self.recover = QPushButton("Kết nối lại / load model")
        self.recover.clicked.connect(self.start_gpu)
        lay.addWidget(self.recover)

    def refresh_gpu(self):
        busy = self.thread is not None
        self.gpu_status.setText("● T4 sẵn sàng" if self.cloud.ready else ("● Cần kiểm tra session" if self.cloud.session else "○ GPU tắt"))
        self.toggle.setText("Tắt GPU" if self.cloud.session else "Bật GPU T4")
        self.toggle.setEnabled(not busy)
        self.generate_btn.setEnabled(self.cloud.ready and not busy)
        for b in (self.status_btn,self.usage_btn,self.recover,self.add,self.remove):
            b.setEnabled(not busy)
        self.recover.setEnabled(not busy and bool(self.cloud.session))

    def task(self, label, fn, success):
        if self.thread is not None:
            return
        self.notice.setText(label)
        self.progress.show()
        self.thread = QThread(self)
        self.worker = Worker(fn)
        self.worker.moveToThread(self.thread)
        self.thread.started.connect(self.worker.run)
        self.on_success = success
        self.worker.done.connect(self.task_succeeded, Qt.ConnectionType.QueuedConnection)
        self.worker.failed.connect(self.show_error)
        self.worker.finished.connect(self.thread.quit)
        self.worker.finished.connect(self.worker.deleteLater)
        self.thread.finished.connect(self.end_task)
        self.thread.finished.connect(self.thread.deleteLater)
        self.refresh_gpu()
        self.thread.start()

    @Slot(object)
    def task_succeeded(self, result):
        try:
            if self.on_success:
                self.on_success(result)
        except Exception as exc:
            self.show_error(str(exc))

    @Slot()
    def end_task(self):
        self.thread = None
        self.worker = None
        self.on_success = None
        self.progress.hide()
        self.refresh_gpu()

    @Slot(str)
    def show_error(self, message):
        self.notice.setText("Lỗi: " + message[-400:])
        QMessageBox.warning(self,"Voice Studio",message[-3000:])

    def start_gpu(self):
        if not self.cloud.session and QMessageBox.question(self,"Bật GPU T4","Tạo một runtime T4 có thể tiêu thụ CU. Tiếp tục?") != QMessageBox.StandardButton.Yes:
            return
        self.task("Đang chuẩn bị GPU và model…", self.cloud.start, self.gpu_started)

    def gpu_started(self, result):
        self.notice.setText("GPU và model sẵn sàng.")
        self.details.setPlainText(str(result or "Model đã sẵn sàng."))

    def toggle_gpu(self):
        if self.cloud.session:
            if QMessageBox.question(self,"Tắt GPU","Giải phóng runtime Colab của ứng dụng?") == QMessageBox.StandardButton.Yes:
                self.task("Đang giải phóng GPU…",self.cloud.stop,lambda _:self.notice.setText("GPU đã tắt."))
        else:
            self.start_gpu()

    def refresh_voices(self):
        current = self.voice.currentData()
        self.voice.clear()
        self.voice_list.clear()
        for name,key in PRESETS:
            self.voice.addItem(name,key)
        for v in self.library.list_voices():
            self.voice.addItem(v["name"],v["id"])
            item = QListWidgetItem(v["name"])
            item.setData(Qt.ItemDataRole.UserRole,v["id"])
            self.voice_list.addItem(item)
        idx = self.voice.findData(current)
        if idx >= 0:
            self.voice.setCurrentIndex(idx)

    def choose_reference(self):
        path,_ = QFileDialog.getOpenFileName(self,"Chọn audio","","Audio (*.wav *.mp3 *.flac *.m4a *.ogg)")
        if path:
            self.reference = path
            self.file_btn.setText(Path(path).name)
            self.consent.setChecked(False)

    def add_voice(self):
        try:
            if not self.reference:
                raise ValueError("Hãy chọn file audio.")
            self.library.add_voice(self.name.text(), self.reference, self.transcript.text(),self.consent.isChecked())
            self.refresh_voices()
            self.name.clear()
            self.transcript.clear()
            self.reference = None
            self.file_btn.setText("Chọn audio mẫu…")
            self.consent.setChecked(False)
            self.notice.setText("Đã lưu giọng trên máy.")
        except Exception as exc:
            self.show_error(str(exc))

    def delete_voice(self):
        item = self.voice_list.currentItem()
        if item and QMessageBox.question(self,"Xóa giọng","Xóa bản ghi mẫu khỏi thư viện cục bộ? Cache GPU sẽ được giải phóng khi tắt runtime.") == QMessageBox.StandardButton.Yes:
            self.library.delete_voice(item.data(Qt.ItemDataRole.UserRole))
            self.refresh_voices()

    def generate(self):
        text = self.text.toPlainText().strip()
        if not text or len(text)>12000:
            self.show_error("Nhập từ 1 đến 12000 ký tự.")
            return
        key = self.voice.currentData()
        label = self.voice.currentText()
        req = {"text":text,"voice":key,"steps":self.quality.currentData(),"speed":self.speed.value()}
        ref = None
        if key not in dict((k,n) for n,k in PRESETS):
            v = self.library.get_voice(key)
            if not v:
                self.show_error("Không tìm thấy giọng.")
                return
            req.update(voice="custom", consent=bool(v["consent"]), ref_text=v["transcript"])
            ref = v["path"]
        def complete(result):
            path, log = result
            self.library.add_history(text,label,path)
            self.refresh_history()
            self.set_audio(path)
            self.notice.setText("Đã tạo âm thanh tổng hợp.")
            self.details.setPlainText(log)
        self.task("OmniVoice đang tạo âm thanh…",lambda:self.cloud.generate(req,ref),complete)

    def set_audio(self,path):
        self.current_output = Path(path)
        self.player.stop()
        self.player.setSource(QUrl.fromLocalFile(str(self.current_output.resolve())))

    def play_pause(self):
        if not self.current_output:
            return
        if self.player.playbackState() == QMediaPlayer.PlaybackState.PlayingState:
            self.player.pause()
        else:
            self.player.play()

    def export_audio(self):
        if not self.current_output:
            return
        dest,_ = QFileDialog.getSaveFileName(self,"Lưu audio tổng hợp","synthetic-voice.wav","WAV (*.wav)")
        if dest:
            try:
                shutil.copyfile(self.current_output,dest)
            except Exception as exc:
                self.show_error(str(exc))

    def refresh_history(self):
        self.history.clear()
        for h in self.library.list_history():
            item = QListWidgetItem(h["voice"]+" • "+h["text"][:90])
            item.setData(Qt.ItemDataRole.UserRole,dict(h))
            self.history.addItem(item)

    def load_history(self,item):
        if item:
            self.set_audio(item.data(Qt.ItemDataRole.UserRole)["path"])
            self.tabs.setCurrentIndex(0)

    def delete_history(self):
        item = self.history.currentItem()
        if item and QMessageBox.question(self,"Xóa audio","Xóa file âm thanh đã tạo?") == QMessageBox.StandardButton.Yes:
            row = item.data(Qt.ItemDataRole.UserRole)
            if self.current_output == Path(row["path"]):
                self.player.stop()
                self.player.setSource(QUrl())
                self.current_output = None
            self.library.delete_history(row["id"])
            self.refresh_history()

    def closeEvent(self,event):
        if self.thread:
            self.notice.setText("Đang có tác vụ; hãy đợi tác vụ kết thúc trước khi đóng.")
            event.ignore()
        elif self.cloud.session:
            if QMessageBox.question(self,"Runtime vẫn có thể đang chạy","Tắt GPU trước khi đóng để tránh tiêu thụ CU? Chọn No để giữ session.") == QMessageBox.StandardButton.Yes:
                self.task("Đang giải phóng GPU…",self.cloud.stop,lambda _:self.notice.setText("GPU đã tắt. Bạn có thể đóng ứng dụng."))
                event.ignore()
            else:
                event.accept()
        else:
            event.accept()

def main():
    app = QApplication(sys.argv)
    app.setApplicationName("VoiceStudio")
    app.setStyleSheet(STYLE)
    root = Path(QStandardPaths.writableLocation(QStandardPaths.StandardLocation.AppLocalDataLocation))
    root.mkdir(parents=True, exist_ok=True, mode=0o700)
    if os.name == "posix":
        root.chmod(0o700)
    lock = QLockFile(str(root / "app.lock"))
    if not lock.tryLock(0):
        QMessageBox.warning(None,"Voice Studio","Ứng dụng đã chạy hoặc đang giữ khóa dữ liệu.")
        return 1
    w = Window(root)
    w.show()
    return app.exec()

if __name__ == "__main__":
    sys.exit(main())
