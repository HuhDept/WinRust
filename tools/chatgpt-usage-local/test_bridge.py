import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import bridge

def bucket(five=37,week=12):
    return {"primary":{"usedPercent":five,"windowDurationMins":300,"resetsAt":1700000000},"secondary":{"usedPercent":week,"windowDurationMins":10080,"resetsAt":1700600000}}
class UsageTests(unittest.TestCase):
    def test_codex_buckets(self):
        r=bridge.normalize({"rateLimitsByLimitId":{"codex":bucket(),"other":bucket(90,90)}})
        self.assertEqual((r["five"],r["week"]),(63,88))
    def test_legacy(self):
        r=bridge.normalize({"rateLimits":bucket()})
        self.assertEqual((r["five"],r["week"]),(63,88))
    def test_other_bucket_not_mislabeled(self):
        self.assertEqual(bridge.normalize({"rateLimitsByLimitId":{"other":bucket()},"rateLimits":bucket()}),{})
    def test_partial(self):
        self.assertEqual(bridge.normalize({"rateLimits":{"secondary":bucket()["secondary"]}})["week"],88)
        self.assertNotIn("five",bridge.normalize({"rateLimits":{"secondary":bucket()["secondary"]}}))
    def test_invalid(self):
        self.assertEqual(bridge.normalize({"rateLimits":bucket(None,float("nan"))}),{})
    def test_clamp(self):
        r=bridge.normalize({"rateLimits":bucket(120,-5)})
        self.assertEqual((r["five"],r["week"]),(0,100))
    def test_publish_no_stale(self):
        with tempfile.TemporaryDirectory() as d,patch.object(bridge,"SETTINGS",Path(d)/"settings"/"chatgpt-usage.ini"):
            bridge.publish({"five":63,"week":88})
            self.assertIn("five = 63",bridge.SETTINGS.read_text())
            bridge.publish({})
            data=bridge.SETTINGS.read_text()
            self.assertIn("until = \n",data)
            self.assertIn("five = -1",data)
if __name__=="__main__":unittest.main()
