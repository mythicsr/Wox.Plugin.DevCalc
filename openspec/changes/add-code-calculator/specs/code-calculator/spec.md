## ADDED Requirements

### Requirement: 即时计算
插件 SHALL 在用户输入 `ccc 算式` 时显示结果，结果是整数时同时显示十六、八、二进制。

#### Scenario: 复制结果
- **WHEN** 用户输入 `ccc 0xff & ~0x0f` 并按 Enter
- **THEN** 剪贴板内容为 `240`

#### Scenario: 算式没写完
- **WHEN** 用户输入 `ccc 1 +`
- **THEN** 插件提示算式还没写完

### Requirement: 多行计算
插件 SHALL 提供多行窗口，支持变量、`$n` 引用、`ans` 和 `#` 注释，并在编辑任意一行后更新所有结果。

#### Scenario: 引用上面的行
- **WHEN** 第 1 行是 `10`，第 2 行是 `$1 + 5`
- **THEN** 第 2 行显示 `15`

#### Scenario: 中间插入一行
- **WHEN** 用户在第 1 行后插入新行，而后面有一行引用 `$2`
- **THEN** 该引用改为 `$3`，结果不变

#### Scenario: 粘贴多行
- **WHEN** 用户粘贴三行算式
- **THEN** 窗口增加为三行并分别计算

### Requirement: 自定义公式
插件 SHALL 支持 `f(x) = 表达式` 形式的公式，并限制递归。

#### Scenario: 无限递归
- **WHEN** 用户定义 `f(n) = f(n + 1)` 并调用 `f(1)`
- **THEN** 插件提示调用次数太多，其他行照常计算

### Requirement: 位宽和补码
插件 SHALL 支持 8、16、32、64、128 位的有符号和无符号整数，超出范围时回绕。

#### Scenario: 无符号回绕
- **WHEN** 用户输入 `u8(250) + 10`
- **THEN** 结果为 `4`

#### Scenario: 负数的补码
- **WHEN** 用户输入 `hex(i32(-5))`
- **THEN** 结果为 `0xFFFFFFFB`

### Requirement: 容量单位
插件 SHALL 识别 B、KB 到 EB、KiB 到 EiB，以及 k、m、g、t、p，不区分大小写，并在结果下方用彩色标签显示易读的写法，1000 进制和 1024 进制 SHALL 使用不同颜色。KB 系列按 1000 换算，KiB 系列按 1024 换算。

#### Scenario: 字节数预览
- **WHEN** 用户输入 `1000000B`
- **THEN** 结果下方的第一个标签是 `1 MB`

#### Scenario: 用按钮添加单位
- **WHEN** 当前行是 `10KB`，用户点 `GB` 按钮
- **THEN** 当前行变为 `10GB`，光标仍在该行

#### Scenario: 两个容量相除
- **WHEN** 用户输入 `10g / 4m`
- **THEN** 结果为不带单位的 `2500`

#### Scenario: 同名变量
- **WHEN** 用户先输入 `m = 3`，再输入 `2m`
- **THEN** 结果为 `6`

### Requirement: 语法高亮
多行窗口 SHALL 用不同颜色显示数字、单位、变量、函数、行引用、文本和注释，没写完或有错的算式也要着色，且不得丢失字符。

#### Scenario: 单位和变量同名
- **WHEN** 已定义 `m = 3`，再输入 `2m + 3k`
- **THEN** `m` 按变量着色，`k` 按单位着色

### Requirement: 窗口置顶
多行窗口 SHALL 在标题栏提供置顶按钮，并记住上次的选择。

#### Scenario: 置顶后切换到其他窗口
- **WHEN** 用户点亮置顶按钮，再激活另一个窗口
- **THEN** 计算器窗口仍显示在前面

### Requirement: 保存和恢复
插件 SHALL 自动保存算式，并允许撤销最近一次清空。

#### Scenario: 重启 Wox
- **WHEN** 用户重启 Wox 后打开窗口
- **THEN** 之前的算式和结果仍在
