import io
import json
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

import jelly_media as media


class Storage(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.lib = media.Library(Path(tmp.name), "http://localhost", limit=10)
        self.rows = {name: dict(name=name, created_ms=i, archived=False)
                     for i, name in enumerate(("a:x", "a:y"), 1)}
        self.listing = patch("jelly_media.listing", return_value=self.rows)
        self.listing.start()
        self.addCleanup(self.listing.stop)
        self.doc = {"name": "a:y", "view": "", "state": {}}
        mock = patch("jelly_media.urlopen", side_effect=lambda *a, **k: io.BytesIO(json.dumps(self.doc).encode()))
        mock.start()
        self.addCleanup(mock.stop)

    def upload(self, stream=b"1234", size=4, filename="film.mp4"):
        return self.lib.upload("a:x", filename, io.BytesIO(stream), size)

    def test_limit_and_partial_cleanup(self):
        with self.assertRaises(media.Problem):
            self.upload(b"x")
        self.assertFalse(list(self.lib.staging.iterdir()))
        self.upload()
        self.assertEqual(self.upload()["id"], self.upload()["id"])
        self.assertEqual(self.lib.status()["used"], 4)
        with self.assertRaises(media.Problem) as e:
            self.upload(b"abcdefg", 7)
        self.assertEqual(e.exception.status, 507)
        self.assertEqual(self.lib.status()["used"], 4)
        with self.assertRaises(media.Problem):
            self.upload(filename="../bad")
        self.assertTrue(self.upload(filename="other.html")["id"].endswith(".bin"))

    def test_shared_move_restore_and_delete(self):
        key = self.upload()["id"]
        self.lib.upload("a:y", "movie", None, 0, key)
        del self.rows["a:x"]
        self.rows["b:z"] = self.rows.pop("a:y")
        self.rows["b:z"]["name"] = "b:z"
        self.lib.cleanup(now=1)
        self.assertFalse(self.lib.cleanup(now=media.GRACE+2))
        self.rows["b:z"]["archived"] = True
        self.lib.cleanup(now=10**6)
        self.rows["b:z"]["archived"] = False
        self.lib.cleanup(now=10**6+1)
        self.rows.clear()
        self.assertFalse(self.lib.cleanup(now=2*10**6))
        self.assertFalse(self.lib.cleanup(now=2*10**6+media.GRACE-1))
        self.assertEqual(self.lib.cleanup(dry_run=True, now=2*10**6+media.GRACE), [key])
        self.assertIn(key, self.lib.files())
        self.assertEqual(self.lib.cleanup(now=2*10**6+media.GRACE), [key])
        self.assertFalse(self.lib.files())

    def test_embedded_copy_and_failed_inventory(self):
        key = self.upload()["id"]
        del self.rows["a:x"]
        self.lib.cleanup(now=1)
        with patch("jelly_media.listing", side_effect=OSError):
            with self.assertRaises(OSError):
                self.lib.cleanup(now=media.GRACE+10)
        self.doc["view"] = '<video src="/media/' + key + '"></video>'
        self.lib.cleanup(now=media.GRACE+10)
        self.assertIn(key, self.lib.files())
        self.doc["view"] = ""
        self.assertFalse(self.lib.cleanup(now=media.GRACE+11))
        with patch("jelly_media.listing", side_effect=[self.rows, {}]):
            with self.assertRaises(media.Problem):
                self.lib.cleanup(now=media.GRACE*3)
        self.assertIn(key, self.lib.files())

    def test_http_and_cli_stream(self):
        with media.ThreadingHTTPServer(("127.0.0.1", 0), media.Handler) as s:
            s.library = self.lib
            thread = threading.Thread(target=s.serve_forever)
            thread.start()
            try:
                url = "http://127.0.0.1:" + str(s.server_port)
                f = self.lib.root / "Küche 1.mp4"
                f.write_bytes(b"test")
                result = media.send(url, "a:x", f)
                self.assertEqual((self.lib.objects / result["id"]).read_bytes(), b"test")
                self.assertEqual(media.send(url, "a:y", reuse=result["id"])["url"], result["url"])
            finally:
                s.shutdown()
                thread.join()


if __name__ == "__main__":
    unittest.main()
