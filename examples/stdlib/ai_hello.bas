' Talk to an AI in three lines.
' With ANTHROPIC_API_KEY (or OPENAI_API_KEY + OPENAI_MODEL, or GEMINI_API_KEY)
' set, an online service answers. Without a key, add the line
'     bot.Use "qwen-0.5b"
' before bot.Say: a small model is downloaded once (~0.5 GB) and runs here.
'$IMPORT:'ai'
DIM bot AS AI
bot.Say "Hello! Introduce yourself in two sentences."
