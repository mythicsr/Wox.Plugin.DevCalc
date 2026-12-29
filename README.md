# Dev Calc

![window](images/window.png)

A multi-line calculator for programmers, as a plugin for [Wox](https://github.com/Wox-launcher/Wox). [English below](#english)

## 使用（需要 Wox 2.5.2 或更高版本）

- 输入 `ccc 算式` 直接看结果，按 `Enter` 复制。整数会同时给出十六、八、二进制。
- 输入 `ccc` 加空格，再按 `Enter` 打开多行窗口。算式会自动保存。

| 用途 | 写法 |
| --- | --- |
| 算术 | `1 + 2 x 3`、`2 ** 10`、`7 // 2`、`10 % 3`、`200 + 10%`、`5!` |
| 变量和引用 | `a = 5`、`a += 1`、`$1 * 2`（第 1 行的结果）、`ans + 1`（上一个结果） |
| 自定义公式 | `f(x) = x**2 + 1`，然后 `f(3)` |
| 条件 | `x > 0 ? 1 : -1` |
| 进制 | `0xff`、`0b101`、`0o17`、`hex(a)`、`a.bin`、`int("ff", 16)` |
| 位运算 | `&` `\|` `^` `~` `<<` `>>` `>>>` |
| 位宽和补码 | `u8(250) + 10`、`hex(i32(-5))`、`rotl(u32(a), 8)`、`popcount` `clz` `ctz` `bit` `bswap` |
| 容量 | `1000000B`、`1.5GB + 200MB`、`10g / 4m`、`512MiB`、`1GB.mib` |
| 数学 | `sin(90°)`、`sqrt` `log(x, base)` `ln` `round(x, 2)` `max` `min` `avg` `gcd` `lcm`、`PI` `e` |
| 文本 | `"hello".base64`、`unbase64` `urlencode` `urldecode` `md5` `sha1` `sha256` `crc32` `tohex` `fromhex` |

| 窗口快捷键 | 作用 |
| --- | --- |
| `Enter` | 在下面新建一行 |
| `↑` `↓` | 切换行 |
| `Ctrl/Cmd+Enter` | 复制这一行的结果，也可以直接点结果 |
| `Ctrl/Cmd+D` | 删除这一行 |
| `Ctrl/Cmd+L` | 清空，可以撤销 |

点窗口下方的 `KB`、`MB`、`GB` 等按钮，可以给当前行末尾加上单位，已有单位时会替换。

标题栏的图钉按钮让窗口一直显示在其他窗口前面，下次打开时保持上次的选择。

结果下方的标签：蓝色是 1000 进制（MB）或带分隔符的整数，橙色是 1024 进制（MiB）或十六进制。

## 需要知道的规则

- `^` 是按位异或，乘方用 `**`。
- `%` 和 `//` 向零取整，与 Go、C 相同。
- 小数按精确值计算，`0.1 + 0.2` 等于 `0.3`。三角函数等结果保留 15 位有效数字。
- `KB`、`MB`、`k`、`m`、`g`、`t` 按 1000 换算，`KiB`、`MiB` 按 1024 换算，大小写都可以。如果定义过同名变量，例如 `m = 3`，`2m` 就是 `2 * m`。
- 没有写位宽的整数不会溢出。
- `sin(x)` 按弧度计算，角度请加 `°` 或写 `rad(x)`。
- 最多 200 行。插件不联网，算式只保存在本机的 Wox 数据目录里。

## English

- Type `ccc 0xff & 0x0f` for an instant result, or `ccc ` and `Enter` for the multi-line window.
- Variables, your own formulas (`f(x) = x**2`), line references (`$1`, `ans`), bitwise operators, wrapping integer types from `u8` to `i128`, sizes such as `1.5GB + 200MB` (`MB` is 1000-based, `MiB` 1024-based), and text encodings and hashes.
- `^` is XOR and `**` is power. Decimal arithmetic is exact. Press Help in the window for the full list.
- No network access. Lines are stored in the local Wox data folder.

## Build

```sh
rustup target add wasm32-wasip1
make test
make package   # dist/wox.plugin.devcalc.wox
```

MIT License

The pin in the title bar keeps the window on top. Blue tags show 1000-based sizes, orange tags 1024-based ones.
