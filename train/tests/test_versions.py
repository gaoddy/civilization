import pytest

from train import versions


def test_matches_expected(monkeypatch):
    monkeypatch.setattr(versions, "installed", lambda: dict(versions.EXPECTED))
    versions.expect_versions()


def test_reports_mismatch(monkeypatch):
    bad = dict(versions.EXPECTED) | {"mlx": "0.31.0"}
    monkeypatch.setattr(versions, "installed", lambda: bad)
    with pytest.raises(RuntimeError, match="mlx"):
        versions.expect_versions()
