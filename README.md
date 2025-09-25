# Reolator 翻译功能使用说明

这是一个基于 Rust 的 OCR 翻译项目，支持实时屏幕文字识别和 AI 翻译。

## 功能特点

- 实时屏幕区域 OCR 识别
- 基于 OpenAI API 的智能翻译
- 自动判断文本变化（使用 Levenshtein 距离）
- 翻译历史记录存储
- 上下文增强翻译（使用最近 40 次翻译记录）
- 透明悬浮窗口显示

## 配置方法

### 1. 环境变量配置

复制 `.env.example` 文件为 `.env`：

```bash
cp .env.example .env
```

编辑 `.env` 文件，设置你的配置：

```env
# 必填：OpenAI API 密钥
OPENAI_API_KEY=sk-your-api-key-here

# 可选：使用的模型（默认 gpt-3.5-turbo）
OPENAI_MODEL=gpt-3.5-turbo

# 可选：数据库路径（默认 sqlite://translations.db）
DATABASE_URL=sqlite://translations.db

# 可选：系统提示词
SYSTEM_PROMPT=你是一个专业的翻译助手，请将文本翻译为中文，保持原文语气和风格。
```

### 2. 环境变量方式

也可以直接设置环境变量：

```bash
export OPENAI_API_KEY="your-api-key-here"
export OPENAI_MODEL="gpt-3.5-turbo"  # 可选
export DATABASE_URL="sqlite://translations.db"  # 可选
```

## 使用方法

### 1. 编译运行

```bash
# 编译项目
cargo build --release

# 运行
cargo run
```

### 2. 使用流程

1. **启动应用**：运行后会显示控制面板
2. **选择区域**：点击 "Start" 按钮进入区域选择模式
3. **框选文字区域**：在屏幕上拖拽选择需要识别的文字区域
4. **自动识别翻译**：程序会自动进行 OCR 识别和 AI 翻译
5. **查看结果**：在悬浮窗口中查看原文和译文

### 3. 操作说明

- **拖拽窗口**：可以拖拽悬浮窗口到任意位置
- **退出程序**：按 `Esc` 键退出
- **智能翻译**：只有当文本变化超过阈值（默认3个字符差异）时才会调用 AI 翻译

## 翻译功能详解

### 1. Levenshtein 距离判断

程序使用 Levenshtein 距离算法判断文本是否发生显著变化：
- 距离 < 3：不触发翻译（避免频繁调用 API）
- 距离 ≥ 3：触发翻译请求

### 2. 上下文增强翻译

每次翻译时会携带最近 40 次的翻译记录作为上下文：
- 帮助 AI 理解语境和专业术语
- 保持翻译风格的一致性
- 提高翻译质量

### 3. 数据库记录

所有翻译记录都会保存到 SQLite 数据库中：
```sql
CREATE TABLE translations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    original_text TEXT NOT NULL,
    translated_text TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
```

## 自定义配置

### 1. 修改翻译模型

支持任何 OpenAI 兼容的模型：
```env
OPENAI_MODEL=gpt-4
OPENAI_MODEL=gpt-3.5-turbo
OPENAI_MODEL=gpt-4-turbo-preview
```

### 2. 自定义提示词

可以根据需要设置系统提示词：
```env
SYSTEM_PROMPT=你是一个专门翻译游戏文本的助手，请将以下日文翻译为中文，保持游戏术语的准确性。
```

### 3. 调整识别阈值

如需修改 Levenshtein 距离阈值，可以在代码中调整：
```rust
let should_translate = levenshtein(&txt, &self.previous_ocr_text) >= 3; // 修改这里的数字
```

## 故障排除

### 1. 翻译不工作

- 检查 `OPENAI_API_KEY` 是否正确设置
- 确认 API 密钥有效且有足够余额
- 查看终端错误信息

### 2. OCR 识别不准确

- 确保选择的区域包含清晰的文字
- 尝试调整屏幕分辨率或文字大小
- 检查 macOS 权限设置

### 3. 数据库问题

- 确保应用有写入权限
- 检查 `DATABASE_URL` 路径是否正确
- 删除 `translations.db` 文件重新创建

## 依赖项

- `openai-api-rs`: OpenAI API 客户端
- `sqlx`: 数据库操作
- `uni-ocr`: OCR 引擎
- `eframe`: GUI 框架
- `xcap`: 屏幕截图
- `tokio`: 异步运行时

## 系统要求

- macOS（使用系统 OCR 引擎）
- Rust 1.70+
- 网络连接（用于 API 调用）

## 许可证

本项目使用 MIT 许可证。

## 贡献

欢迎提交 Issue 和 Pull Request！
