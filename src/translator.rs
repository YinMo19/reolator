use anyhow::{Result, anyhow};
use openai_api_rs::v1::api::OpenAIClient;
use openai_api_rs::v1::chat_completion::{
    ChatCompletionMessage, ChatCompletionRequest, Content, MessageRole,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationRecord {
    pub id: Option<i64>,
    pub original_text: String,
    pub translated_text: String,
    pub created_at: String,
}

pub struct Translator {
    client: OpenAIClient,
    db_pool: Arc<Mutex<Option<SqlitePool>>>,
    model: String,
    system_prompt: String,
}

impl Translator {
    pub fn new(api_key: String) -> Result<Self> {
        let client = OpenAIClient::builder()
            .with_api_key(api_key)
            .build()
            .map_err(|e| anyhow!("Failed to create OpenAI client: {}", e))?;

        Ok(Self {
            client,
            db_pool: Arc::new(Mutex::new(None)),
            model: "gpt-3.5-turbo".to_string(),
            system_prompt: String::new(), // 用户可以自己设置
        })
    }

    pub fn with_model(mut self, model: String) -> Self {
        self.model = model;
        self
    }

    pub fn with_system_prompt(mut self, prompt: String) -> Self {
        self.system_prompt = prompt;
        self
    }

    /// 初始化数据库连接和表结构
    pub async fn init_database(&self, database_url: &str) -> Result<()> {
        let pool = SqlitePool::connect(database_url).await?;

        // 创建翻译记录表
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS translations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                original_text TEXT NOT NULL,
                translated_text TEXT NOT NULL,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )
            "#,
        )
        .execute(&pool)
        .await?;

        let mut db_pool = self.db_pool.lock().await;
        *db_pool = Some(pool);

        Ok(())
    }

    /// 获取最近的翻译记录作为上下文
    async fn get_recent_translations(&self, limit: i32) -> Result<Vec<TranslationRecord>> {
        let db_pool = self.db_pool.lock().await;
        let pool = db_pool
            .as_ref()
            .ok_or_else(|| anyhow!("Database not initialized"))?;

        let rows = sqlx::query(
            "SELECT id, original_text, translated_text, created_at FROM translations ORDER BY created_at DESC LIMIT ?"
        )
        .bind(limit)
        .fetch_all(pool)
        .await?;

        let mut records = Vec::new();
        for row in rows {
            records.push(TranslationRecord {
                id: Some(row.get("id")),
                original_text: row.get("original_text"),
                translated_text: row.get("translated_text"),
                created_at: row.get("created_at"),
            });
        }

        // 反转顺序，让最老的在前面
        records.reverse();
        Ok(records)
    }

    /// 保存翻译记录到数据库
    async fn save_translation(&self, original: &str, translated: &str) -> Result<()> {
        let db_pool = self.db_pool.lock().await;
        let pool = db_pool
            .as_ref()
            .ok_or_else(|| anyhow!("Database not initialized"))?;

        sqlx::query("INSERT INTO translations (original_text, translated_text) VALUES (?, ?)")
            .bind(original)
            .bind(translated)
            .execute(pool)
            .await?;

        Ok(())
    }

    /// 构建带上下文的提示词
    fn build_prompt_with_context(
        &self,
        text: &str,
        context: &[TranslationRecord],
    ) -> Vec<ChatCompletionMessage> {
        let mut messages = Vec::new();

        // 系统提示词
        if !self.system_prompt.is_empty() {
            messages.push(ChatCompletionMessage {
                role: MessageRole::user,
                content: Content::Text(self.system_prompt.clone()),
                name: None,
                tool_calls: None,
                tool_call_id: None,
            });
        }

        // 添加上下文翻译记录
        if !context.is_empty() {
            let mut context_text =
                String::from("以下是最近的翻译记录作为上下文参考，请保持翻译风格的一致性：\n\n");

            for record in context {
                context_text.push_str(&format!(
                    "原文: {}\n译文: {}\n\n",
                    record.original_text, record.translated_text
                ));
            }

            messages.push(ChatCompletionMessage {
                role: MessageRole::user,
                content: Content::Text(context_text),
                name: None,
                tool_calls: None,
                tool_call_id: None,
            });
        }

        // 当前需要翻译的文本
        messages.push(ChatCompletionMessage {
            role: MessageRole::user,
            content: Content::Text(format!("请将以下文本翻译为中文：\n{}", text)),
            name: None,
            tool_calls: None,
            tool_call_id: None,
        });

        messages
    }

    /// 执行翻译
    pub async fn translate(&mut self, text: &str) -> Result<String> {
        if text.trim().is_empty() {
            return Ok(String::new());
        }

        let context = self.get_recent_translations(40).await.unwrap_or_default();

        let messages = self.build_prompt_with_context(text, &context);

        let req = ChatCompletionRequest::new(self.model.clone(), messages)
            .max_tokens(10000)
            .temperature(0.3);

        // 发送翻译请求
        println!("Sending web req.");
        let result = self.client.chat_completion(req).await?;

        let translated_text = result
            .choices
            .first()
            .and_then(|choice| choice.message.content.as_ref())
            .map(|text| text.trim().to_string())
            .unwrap_or_default();

        // 保存翻译记录
        if let Err(e) = self.save_translation(text, &translated_text).await {
            eprintln!("Failed to save translation: {}", e);
        }

        Ok(translated_text)
    }
}

#[derive(Debug, Clone)]
pub struct TranslatorConfig {
    pub api_key: String,
    pub model: String,
    pub system_prompt: String,
    pub database_url: String,
    pub levenshtein_threshold: usize,
}

impl Default for TranslatorConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: "gpt-3.5-turbo".to_string(),
            system_prompt: std::env::var("SYSTEM_PROMPT").unwrap_or("你是一个专业的日英中翻译助手，请将给定的文本准确翻译为中文。保持原文的语气和风格，注意上下文的连贯性。".to_string()),
            database_url: "sqlite://translations.db".to_string(),
            levenshtein_threshold: 3,
        }
    }
}
