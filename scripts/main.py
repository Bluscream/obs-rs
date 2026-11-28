import argparse
import json
import asyncio
import os
from contextlib import contextmanager
import obsws_python as obs


def connection_settings():
    """obs-websocket host, port and password: command-line arguments first, then the
    OBS_HOST / OBS_PORT / OBS_PASSWORD environment variables, then OBS's defaults
    (localhost:4455, no password). Never hard-code the password here."""
    parser = argparse.ArgumentParser(description="Switch OBS scenes with sway workspaces.")
    parser.add_argument("--host", default=os.environ.get("OBS_HOST", "localhost"))
    parser.add_argument("--port", type=int, default=int(os.environ.get("OBS_PORT", "4455")))
    parser.add_argument(
        "--password",
        default=os.environ.get("OBS_PASSWORD", ""),
        help="prefer the OBS_PASSWORD environment variable: arguments show up in process lists",
    )
    args = parser.parse_args()
    return {"host": args.host, "port": args.port, "password": args.password}


conn_param = {}

WORKSPACE_TO_SCENE = {
    "1": "screensaver",
}

DEFAULT_SCENE = "screencast"

STOP_SIGNAL = asyncio.Event()


@contextmanager
def obs_client():
    with obs.ReqClient(**conn_param) as client:
        yield client


def switch_scene(client, scene_name):
    print(f"Switching to scene: {scene_name}")
    res = client.set_current_program_scene(scene_name)
    print(f"RESULT: {res}")


async def listen_for_workspaces():
    proc = await asyncio.create_subprocess_exec(
        "swaymsg",
        "-t",
        "subscribe",
        "-m",
        '["workspace"]',
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.PIPE,
    )

    with obs_client() as client:
        while not STOP_SIGNAL.is_set():
            line = await proc.stdout.readline()
            if line:
                try:
                    data = json.loads(line.decode("utf-8"))
                    if data.get("change") == "focus":
                        current_workspace = data["current"]["name"]
                        print(f"Current workspace: {current_workspace}")
                        scene = WORKSPACE_TO_SCENE.get(current_workspace, DEFAULT_SCENE)
                        switch_scene(client, scene)
                except Exception as e:
                    print(f"⚠️ JSON parse error: {e}")


if __name__ == "__main__":
    conn_param.update(connection_settings())
    try:
        asyncio.run(listen_for_workspaces())
    except KeyboardInterrupt:
        STOP_SIGNAL.set()
        print("Shutting down...")
