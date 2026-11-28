# scripts

Python helpers that talk to a running OBS Studio over
[obs-websocket](https://github.com/obsproject/obs-websocket) (built into OBS 28+), using
[`obsws-python`](https://pypi.org/project/obsws-python/). They are development aids, not
part of any plugin.

## `main.py`: switch scenes with sway workspaces

Subscribes to [sway](https://swaywm.org/) workspace focus events (`swaymsg -t subscribe`)
and switches OBS's program scene to match: workspaces listed in `WORKSPACE_TO_SCENE` map to
their scene, every other workspace to `DEFAULT_SCENE`. Ctrl+C stops it.

```sh
cd scripts
OBS_PASSWORD='your obs-websocket password' uv run main.py
# or: python -m pip install obsws-python && OBS_PASSWORD=… python main.py
```

Connection settings, each from a command-line argument, else an environment variable, else
OBS's default:

| Argument | Environment variable | Default |
| :--- | :--- | :--- |
| `--host` | `OBS_HOST` | `localhost` |
| `--port` | `OBS_PORT` | `4455` |
| `--password` | `OBS_PASSWORD` | none |

Prefer `OBS_PASSWORD` over `--password`: command-line arguments are visible to other users in
process lists.

Requires Python ≥ 3.12, sway, and obs-websocket enabled in OBS
(**Tools → WebSocket Server Settings**).
