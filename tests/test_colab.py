import subprocess
import tempfile
import unittest
from pathlib import Path
from voice_studio.colab import Colab, ColabError

class ColabTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.calls = []
        def fake(args, **kwargs):
            self.calls.append(args)
            out = "VOICE_MODEL_READY NVIDIA T4" if args[1] == "exec" else "ok"
            return subprocess.CompletedProcess(args, 0, out, "")
        self.client = Colab(self.tmp.name, runner=fake)

    def test_default_off(self):
        self.assertEqual(self.client.status(), "GPU OFF")
        self.assertEqual(self.calls, [])
        with self.assertRaises(ColabError):
            self.client.generate({"text":"hello"})

    def test_manual_t4_and_stop(self):
        self.client.start()
        self.assertIn("--gpu", self.calls[0])
        self.assertEqual(self.calls[0][-1], "T4")
        session = self.client.session
        self.client.start()
        self.assertEqual(sum(c[1] == "new" for c in self.calls), 1)
        self.client.stop()
        self.assertEqual(self.calls[-1], ["colab","stop","-s",session])
        self.assertIsNone(self.client.session)

    def test_recover_owned_session(self):
        self.client.start()
        other = Colab(self.tmp.name, runner=self.client.runner)
        other.start()
        self.assertEqual(sum(c[1] == "new" for c in self.calls), 1)

    def test_failed_stop_keeps_marker(self):
        self.client.start()
        name = self.client.session
        self.client.runner = lambda args, **kwargs: subprocess.CompletedProcess(args, 1, "", "stop failed")
        with self.assertRaises(ColabError):
            self.client.stop()
        self.assertEqual(self.client.session, name)
        self.assertFalse(self.client.ready)

    def test_consent_required(self):
        self.client.start()
        with self.assertRaises(ValueError):
            self.client.generate({"voice":"custom"}, "reference.wav")

if __name__ == "__main__":
    unittest.main()
