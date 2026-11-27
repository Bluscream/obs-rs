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
uv run main.py        # or: python -m pip install obsws-python && python main.py
```

Requires Python ≥ 3.12, sway, and obs-websocket enabled in OBS
(**Tools → WebSocket Server Settings**).

> [!WARNING]
> The connection settings (`host`, `port`, `password`) are hard-coded in `conn_param` at the
> top of `main.py`. Put your own obs-websocket password there locally and don't commit it.
