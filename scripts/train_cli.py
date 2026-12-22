"""Exercise the CLI, configuration migration, plugin host and language server."""

import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time


def exercise_formatter(stream, directory, source):
    def send(message):
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        stream.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        stream.flush()

    def request(method, params, number=None):
        message = {"method": method, "params": params}

        if number is not None:
            message["id"] = number

        send(message)

        if number is None:
            return

        while True:
            headers = {}

            while True:
                line = stream.readline()

                if not line:
                    raise EOFError("Language server disconnected")

                if not line.strip():
                    break

                key, value = line.split(b":", 1)
                headers[key.lower()] = value.strip()

            reply = json.loads(stream.read(int(headers[b"content-length"])))

            if "method" in reply:
                if "id" in reply:
                    result = [{}] if reply["method"] == "workspace/configuration" else None
                    send({"id": reply["id"], "result": result})

                continue

            if reply.get("id") == number:
                if "error" in reply:
                    raise RuntimeError(reply["error"])

                return reply["result"]

    root = directory.as_uri()
    request("initialize", {
        "processId": None,
        "rootUri": root,
        "capabilities": {},
        "workspaceFolders": [{"uri": root, "name": "test"}],
    }, 1)
    request("initialized", {})
    uri = f"{root}/main.js"
    request("textDocument/didOpen", {"textDocument": {
        "uri": uri,
        "languageId": "javascript",
        "version": 1,
        "text": source,
    }})
    params = {"textDocument": {"uri": uri}, "options": {"tabSize": 2, "insertSpaces": True}}

    for i in range(20):
        if request("textDocument/formatting", params, 200 + i):
            break

        time.sleep(0.02)
    else:
        raise RuntimeError("The language server did not return edits")

    for i in range(3, 103):
        edits = request("textDocument/formatting", params, i)

        if not edits:
            raise RuntimeError("Missing formatting edits")



def train_windows_server(server, version, directory, source):
    import ctypes
    from ctypes import wintypes
    import io
    import msvcrt
    import threading

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    get_pid = kernel.GetNamedPipeServerProcessId
    get_pid.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.ULONG)]
    get_pid.restype = wintypes.BOOL
    address = rf"\\.\pipe\biome-service-{version}"

    for _ in range(500):
        if server.poll() is not None:
            raise RuntimeError("The training language server exited before connecting")

        try:
            pipe = open(address, "r+b", buffering=0)
            break
        except FileNotFoundError:
            time.sleep(0.01)
    else:
        raise TimeoutError("Language server did not create its pipe")

    with pipe:
        owner = wintypes.ULONG()

        if not get_pid(msvcrt.get_osfhandle(pipe.fileno()), ctypes.byref(owner)):
            raise ctypes.WinError(ctypes.get_last_error())

        if owner.value != server.pid:
            raise RuntimeError("A different Biome daemon owns the pipe. Use a clean training host.")

        with io.BufferedRWPair(pipe, pipe) as stream:
            timeout = threading.Timer(45, server.kill)
            timeout.start()

            try:
                exercise_formatter(stream, directory, source)
            finally:
                timeout.cancel()


def run_server(binary, directory, env, version, source):
    command = [binary, "__run_server", "--watcher-kind=none", "--stop-on-disconnect"]

    if sys.platform == "win32":
        with subprocess.Popen(command, cwd=directory, env=env) as server:
            try:
                train_windows_server(server, version, directory, source)

                if server.wait(timeout=10):
                    raise RuntimeError("Language server failed")

                return
            finally:
                if server.poll() is None:
                    server.terminate()

    # Unix socket paths have a short platform-dependent length limit
    with tempfile.TemporaryDirectory(prefix="b-", dir="/tmp") as home:
        config = dict(env, HOME=home, XDG_CACHE_HOME=home)
        cache = Path(home) / ("Library/Caches/dev.biomejs.biome" if sys.platform == "darwin" else "biome")
        (cache / "biome-logs").mkdir(parents=True)
        address = str(cache / "biome-daemon" / f"biome-socket-{version}")

        with subprocess.Popen(command, cwd=directory, env=config) as server:
            try:
                with socket.socket(socket.AF_UNIX) as client:
                    client.settimeout(8)

                    for _ in range(500):
                        try:
                            client.connect(address)
                            break
                        except (FileNotFoundError, ConnectionRefusedError):
                            time.sleep(0.01)
                    else:
                        raise TimeoutError("Language server did not start")

                    with client.makefile("rwb") as stream:
                        exercise_formatter(stream, directory, source)

                if server.wait(timeout=10):
                    raise RuntimeError("Language server failed")

            finally:
                if server.poll() is None:
                    server.terminate()


def collect_sources(repo, sources):
    inputs = {
        "biome": [
            "packages",
            "crates/biome_css_formatter/tests/specs/css",
            "crates/biome_graphql_formatter/tests/specs",
            "crates/biome_html_formatter/tests/specs",
        ],
        "rolldown": ["packages/rolldown/src", "packages/debug/src", "docs"],
        "oxc": ["npm", "napi", "apps"],
    }
    extensions = {".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".css", ".html", ".graphql", ".json"}

    for project, directories in inputs.items():
        checkout = repo if project == "biome" else repo / "target" / "pgo" / project

        if not checkout.is_dir():
            raise SystemExit(f"Missing {checkout}. See the sparse checkouts in release.yml.")

        files = subprocess.check_output(
            ["git", "ls-files", "-z", "--", *directories], cwd=checkout
        ).decode().split("\0")

        for name in files:
            path = checkout / name

            if path.suffix not in extensions or "biome.json" in path.name:
                continue

            if path.is_symlink() or not path.is_file() or path.stat().st_size >= 500_000:
                continue

            target = sources / project / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)


def train_cli(binary, repo, sources, env, version):
    work = sources.parent

    def run(*args, cwd=work, expected=None):
        result = subprocess.run(
            [binary, *args], cwd=cwd, env=env, encoding="utf-8",
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=180,
        )

        if expected is None:
            matched = re.search(r"\b[1-9]\d* files? in\b", result.stdout)
        else:
            matched = expected in result.stdout

        if result.returncode not in (0, 1) or not matched:
            raise RuntimeError(f"{args} did not produce {expected or 'a positive file count'}\n{result.stdout[-1600:]}")

    for mode in ["format", "lint", "check", "ci"]:
        run(mode, "train", "--max-diagnostics=5", "--colors=off")

    run("search", "`throw new Error($args)`", "train/rolldown", "--max-diagnostics=0")
    run("lint", "--only=nursery/useReactCompiler", "train", "--max-diagnostics=0")
    run("--version", expected=version)

    react = work / "react"
    react.mkdir()
    (react / "package.json").write_text('{"dependencies":{"react":"^19.0.0"}}')
    (react / "Toolbar.jsx").write_text("""import { useState } from "react";
export function Toolbar({ visible }) {
    if (visible) {
        useState("first");
    }

    return <nav />;
}
""")
    run(
        "lint", "--only=nursery/useReactCompiler", "Toolbar.jsx",
        cwd=react, expected="lint/nursery/useReactCompiler",
    )

    markup = work / "markup"
    markup.mkdir()
    config = {
        language: {"formatter": {"enabled": True}, "linter": {"enabled": True}}
        for language in ["css", "html", "graphql"]
    }
    config["html"]["experimentalFullSupportEnabled"] = True
    (markup / "biome.json").write_text(json.dumps(config))
    crates = sources / "biome/crates"

    for language in config:
        samples = crates / f"biome_{language}_formatter/tests/specs"
        target = markup / language
        shutil.copytree(samples, target)
        run("format", language, "--max-diagnostics=0", cwd=markup)

    pages = markup / "pages"
    pages.mkdir()

    for i in range(12):
        rows = "".join(
            f'<tr><th scope="row">Item {j}</th><td><a href="/shop/{i}/{j}">Order</a></td>'
            f'<td><button type="button" data-quantity="{j % 13}">Add to cart</button></td></tr>'
            for j in range(320)
        )
        (pages / f"stock-{i}.html").write_text(
            f"<!doctype html><html lang=\"en\"><head><title>Store {i}</title></head>"
            f"<body><main><table><tbody>{rows}</tbody></table></main></body></html>"
        )

    run("format", "--write", "pages", cwd=markup, expected="Formatted 12 files")
    run("check", "pages", "--max-diagnostics=0", cwd=markup, expected="Checked 12 files")

    plugin = work / "plugin"
    (plugin / "src").mkdir(parents=True)
    (plugin / "biome.json").write_text('{"plugins":["./trace.js"]}')
    (plugin / "trace.js").write_text("""import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
export const trace = defineRule({
    query: ast("JS_CALL_EXPRESSION"),
    run(node) {
        registerDiagnostic(node, "warning", "Call found");
    }
});
""")

    for file in (sources / "rolldown/packages/rolldown/src").glob("*.ts"):
        shutil.copyfile(file, plugin / "src" / file.name)

    (plugin / "sample.js").write_text("alert(42);")
    run("lint", "sample.js", cwd=plugin, expected="Call found")
    run("lint", "--max-diagnostics=1", "src", cwd=plugin)

    lsp = work / "lsp"
    lsp.mkdir()
    (lsp / "biome.json").write_text('{"formatter":{"indentStyle":"space"}}')
    run_server(binary, lsp, env, version, "(function(x) {return x?.toString()})(5);\n" * 30)

    fixtures = (repo / "crates/biome_cli/tests/cases/migrate_v2.rs").read_text(encoding="utf-8")
    inputs = fixtures.split('r#"{')[2:6]

    if len(inputs) != 4:
        raise RuntimeError("The upstream migration fixtures have changed")

    for i, fixture in enumerate(inputs):
        directory = work / f"migration{i}"
        directory.mkdir()
        (directory / "biome.json").write_text("{" + fixture.split('}"#')[0] + "}")
        run("migrate", cwd=directory, expected="Configuration file can be updated")


if __name__ == "__main__":
    repo = Path(__file__).resolve().parents[1]
    binary = Path(sys.argv[1]).resolve(strict=True)
    package = repo / "packages/@biomejs/biome/package.json"
    version = json.loads(package.read_text(encoding="utf-8"))["version"]

    with tempfile.TemporaryDirectory() as directory:
        sources = Path(directory) / "train"
        collect_sources(repo, sources)
        train_cli(binary, repo, sources, os.environ.copy(), version)
