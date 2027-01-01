#!/usr/bin/env python3
"""Unit tests for scripts/check-locales.py."""
from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-locales.py"
SPEC = importlib.util.spec_from_file_location("check_locales", SCRIPT)
assert SPEC and SPEC.loader
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class CheckLocalesTests(unittest.TestCase):
    def test_valid_catalog_and_missing_key_reports_coverage(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text(
                '"common.ok" = "OK"\n"common.hi" = "Hi {name}, {{literal}} {}"\n',
                encoding="utf-8",
            )
            (d / "de.toml").write_text(
                '"common.hi" = "Hallo {name}, {{literal}} {}"\n',
                encoding="utf-8",
            )
            errors, coverage = MOD.check_locales(d)
            self.assertEqual(errors, [])
            self.assertEqual(coverage, ["de: 1/2 (50.0%)"])

    def test_unknown_key_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text('"common.ok" = "OK"\n', encoding="utf-8")
            (d / "fr.toml").write_text('"common.extra" = "Extra"\n', encoding="utf-8")
            errors, _ = MOD.check_locales(d)
            self.assertEqual(len(errors), 1)
            self.assertIn("unknown key", errors[0])

    def test_placeholder_mismatch_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text('"msg" = "Found {} in {dir}"\n', encoding="utf-8")
            (d / "ru.toml").write_text('"msg" = "Найдено {}"\n', encoding="utf-8")
            errors, _ = MOD.check_locales(d)
            self.assertEqual(len(errors), 1)
            self.assertIn("placeholder mismatch", errors[0])

    def test_duplicate_key_and_non_string_fail(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text('"a" = "x"\n', encoding="utf-8")
            (d / "es.toml").write_text('"a" = "1"\n"a" = "2"\n', encoding="utf-8")
            (d / "pl.toml").write_text('"a" = 123\n', encoding="utf-8")
            errors, _ = MOD.check_locales(d)
            self.assertEqual(len(errors), 2)


    def test_per_crate_subdirs_merge_and_validate(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text('"common.ok" = "OK"\n', encoding="utf-8")
            sub = d / "topbar"
            sub.mkdir()
            (sub / "en.toml").write_text('"topbar.clock" = "Clock {}"\n', encoding="utf-8")
            (d / "de.toml").write_text('"common.ok" = "OK"\n', encoding="utf-8")
            (sub / "de.toml").write_text('"topbar.clock" = "Uhr {}"\n', encoding="utf-8")
            errors, coverage = MOD.check_locales(d)
            self.assertEqual(errors, [])
            self.assertEqual(coverage, ["de: 2/2 (100.0%)"])

    def test_duplicate_key_across_subdir_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text('"common.ok" = "OK"\n', encoding="utf-8")
            sub = d / "topbar"
            sub.mkdir()
            (sub / "en.toml").write_text('"common.ok" = "Dup"\n', encoding="utf-8")
            (d / "de.toml").write_text('"common.ok" = "OK"\n', encoding="utf-8")
            (sub / "de.toml").write_text('"common.ok" = "Doppelt"\n', encoding="utf-8")
            errors, _ = MOD.check_locales(d)
            self.assertEqual(len(errors), 2)
            self.assertTrue(all("duplicate key" in e for e in errors))

    def test_indexed_positional_placeholders_match_implicit(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            d = Path(td)
            (d / "en.toml").write_text('"k" = "{} of {} files"\n', encoding="utf-8")
            (d / "ja.toml").write_text('"k" = "{1} 個中 {0}"\n', encoding="utf-8")
            errors, _ = MOD.check_locales(d)
            self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()
