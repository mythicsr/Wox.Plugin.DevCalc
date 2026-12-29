# Wox 插件 Dev Calc

## Why
Wox 自带的计算器只算单行四则运算，转换器能转进制，但两者都没有变量、公式、位运算和整数位宽。uTools 的 Code Calc 用起来方便，用户想在更轻的 Wox 上得到类似体验。

## What Changes
- 新增 Wox 插件 Dev Calc（触发词 `ccc`），用 Rust 编译成 WASM，由 Wox 内置运行时执行。
- 搜索框里即时计算，同时给出其他进制。
- 多行计算窗口：变量、自定义公式、`$n` 引用、自动保存。
- 位运算、8 到 128 位的有符号和无符号整数、常用文本编码和哈希。

## Impact
- 新增 capability：`code-calculator`
- 不联网，不读文件。权限只有写剪贴板和打开插件窗口。
