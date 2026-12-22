from __future__ import annotations

import importlib.util
import sys
import types
from pathlib import Path

import yaml


PLUGIN_DIR = Path(__file__).resolve().parents[2] / "kindle-plugin"
LIVE_PAGE_MCP = (
    Path(__file__).resolve().parents[2] / "integrations" / "live-page" / "live_page_mcp.py"
)


def test_plugin_package_has_required_files() -> None:
    assert {"__init__.py", "adapter.py", "plugin.yaml", "after-install.md"} <= {
        path.name for path in PLUGIN_DIR.iterdir() if path.is_file()
    }


def test_manifest_is_installer_ready_and_collision_free() -> None:
    raw = (PLUGIN_DIR / "plugin.yaml").read_bytes()
    assert not raw.startswith(b"\xef\xbb\xbf")

    manifest = yaml.safe_load(raw.decode("utf-8"))
    assert manifest["manifest_version"] == 1
    assert manifest["name"] == "kindle-scribe"
    assert manifest["kind"] == "platform"
    assert manifest["name"] != "kindle-platform"
    assert manifest["python_dependencies"] == ["aiohttp>=3.9,<4"]
    assert any(
        entry.get("name") == "KINDLE_INGEST_TOKEN"
        and entry.get("password") is True
        and "secret" not in entry
        for entry in manifest["requires_env"]
    )
    optional = {entry["name"]: entry for entry in manifest["optional_env"]}
    assert {"KINDLE_USER", "KINDLE_HOME_CHANNEL"} <= optional.keys()
    assert "password" not in optional["KINDLE_USER"]
    assert "password" not in optional["KINDLE_HOME_CHANNEL"]


def test_install_guidance_uses_persistent_plugin_installer() -> None:
    readme = (PLUGIN_DIR.parents[0] / "README.md").read_text(encoding="utf-8")
    assert (
        "hermes plugins install "
        "lEWFkRAD/hermes-agents-guide-to-the-galaxy/kindle-plugin --enable"
    ) in readme
    assert "hermes-agent/plugins/platforms/kindle" not in readme


def _load_live_page_mcp():
    spec = importlib.util.spec_from_file_location("live_page_mcp_test", LIVE_PAGE_MCP)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    saved = {k: sys.modules.get(k) for k in ("mcp", "mcp.server", "mcp.server.fastmcp")}
    injected = False
    if "mcp.server.fastmcp" not in sys.modules:
        try:
            import mcp.server.fastmcp  # noqa: F401
        except ImportError:
            injected = True
            mcp_mod = types.ModuleType("mcp")
            server_mod = types.ModuleType("mcp.server")
            fastmcp_mod = types.ModuleType("mcp.server.fastmcp")

            class _StubFastMCP:
                def __init__(self, _name: str) -> None:
                    pass

                def tool(self):
                    return lambda fn: fn

            fastmcp_mod.FastMCP = _StubFastMCP  # type: ignore[attr-defined]
            sys.modules["mcp"] = mcp_mod
            sys.modules["mcp.server"] = server_mod
            sys.modules["mcp.server.fastmcp"] = fastmcp_mod
    try:
        spec.loader.exec_module(module)
    finally:
        if injected:
            for key, prior in saved.items():
                if prior is None:
                    sys.modules.pop(key, None)
                else:
                    sys.modules[key] = prior
    return module


def test_live_page_mcp_resolves_hermes_home_and_windows_localappdata(tmp_path: Path) -> None:
    mod = _load_live_page_mcp()
    local_app = tmp_path / "LocalAppData"
    win_home = mod._resolve_hermes_home(
        {"LOCALAPPDATA": str(local_app)},
        platform="win32",
        home_dir=tmp_path / "UserHome",
    )
    assert win_home == local_app / "hermes"

    posix_home = mod._resolve_hermes_home(
        {"HERMES_DATA_DIR_SUFFIX": "-beta"},
        platform="linux",
        home_dir=tmp_path / "UserHome",
    )
    assert posix_home == tmp_path / "UserHome" / ".hermes-beta"

    profile_home = tmp_path / "custom-hermes"
    assert (
        mod._resolve_data_dir({"HERMES_HOME": str(profile_home)}, repo_root=tmp_path / "repo")
        == profile_home / "notebook" / "data"
    )

    packaged_data = local_app / "hermes" / "notebook" / "data"
    packaged_data.mkdir(parents=True)
    assert (
        mod._resolve_data_dir(
            {"LOCALAPPDATA": str(local_app)},
            repo_root=tmp_path / "empty-repo",
            platform="win32",
            home_dir=tmp_path / "UserHome",
        )
        == packaged_data
    )
