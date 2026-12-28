# ◆ ZTop

A btop-style system monitor for Linux, written in Rust and dressed in the Zerbaib theme.

- **CPU**: history graph, per-core meters, frequency, temperature, load average
- **Memory and disks**: RAM, swap, disk usage and throughput
- **Network**: mirrored download and upload graphs for each interface
- **Processes**: sorting, filtering, tree view, details, signals (always confirmed)
- Keyboard and mouse control, dark and light variants

A terminal with true color and Unicode support is required.

## Install

```sh
# From source
cargo build --release
./target/release/ztop

# As a Debian package
scripts/build-deb.sh
sudo apt install ./dist/ztop_*.deb
```

## Keys

| Key | Action |
|---|---|
| `1` `2` `3` `4` | Toggle the CPU, memory, network and process panels |
| `↑` `↓` `PgUp` `PgDn` `Home` `End` | Move the selection |
| `←` `→` / `r` | Change the sort column / reverse the order |
| `e` | Toggle the process tree |
| `/` or `f` | Filter by name, command, user or PID (`Esc` clears it) |
| `Enter` | Toggle process details |
| `t` / `k` / `s` | Terminate / kill / choose a signal |
| `n` / `b` | Next / previous network interface |
| `+` / `-` | Slower / faster refresh |
| `Space` | Pause |
| `c` | Switch between dark and light |
| `?` / `q` | Help / quit |

With the mouse: click a process to select it, click it again for its details, click a column
header to sort, click the network panel to change the interface, and scroll the process list.

## Configuration

ZTop reads `~/.config/ztop/config.toml` (or `$XDG_CONFIG_HOME/ztop/config.toml`). Create it from
the defaults:

```sh
mkdir -p ~/.config/ztop
ztop --print-config > ~/.config/ztop/config.toml
```

| Option | Default | Description |
|---|---|---|
| `theme` | `"dark"` | `"dark"` or `"light"` |
| `transparent` | `false` | Keep the terminal background |
| `interval_ms` | `1000` | Refresh interval, from 250 to 60000 |
| `panels` | all | Any of `"cpu"`, `"mem"`, `"net"`, `"proc"` |
| `sort` | `"cpu"` | `"pid"`, `"name"`, `"user"`, `"io"`, `"mem"` or `"cpu"` |
| `reverse` | `false` | Reverse the sort order |
| `tree` | `false` | Start with the process tree |
| `per_core` | `false` | Process CPU usage relative to one core |
| `interface` | `""` | Network interface to show first; empty picks the busiest one |

`--config`, `--theme` and `--interval` override the file; see `ztop --help`.

## Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 95   # needs cargo-llvm-cov
```

## License

[MIT](LICENSE)
