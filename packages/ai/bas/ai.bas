'===============================================================================
' QBNex Standard Library - ai ('$IMPORT:'ai')
'===============================================================================
' Talk to an AI in three lines. One set of commands for a model on this
' computer and for an online service (Anthropic, OpenAI, Gemini, Ollama, ...).
'
'   '$IMPORT:'ai'
'   DIM bot AS AI
'   bot.Say "Hello, introduce yourself"   ' the answer appears word by word
'
' Choose who answers with one string (nothing is loaded until the first question):
'   bot.Use "anthropic"                  ' key from ANTHROPIC_API_KEY
'   bot.Use "ollama:llama3.2:3b"         ' service:model, split at the first ":"
'   bot.Use "qwen-0.5b"                  ' a small model, downloaded once, runs here
'   bot.Use "C:\models\x.gguf"           ' a model file or Hugging Face folder
' Without Use: the QBNEX_AI environment variable, else the first service
' with a key in the environment (anthropic, openai with OPENAI_MODEL, gemini).
'
' Asking: bot.Say (prints), a$ = bot.Ask(q$) (waits), or stream it yourself:
'   bot.Start "Tell a story": DO WHILE bot.More: PRINT bot.Piece;: LOOP
' Settings (before or after Use): bot.System, bot.Temperature, bot.MaxTokens,
' bot.Key, bot.Server, bot.Timeout, bot.Option name$, value$.
' Errors never stop the program: Ask returns "", Say prints "[AI error] ...",
' and bot.Error / LastError hold the message.
'===============================================================================

'$IMPORT:'llm'
'$IMPORT:'ext'

TYPE AI
    AiKind AS LONG       ' 0 = not chosen, 1 = online service, 2 = model on this computer
    AiHandle AS LONG     ' the conversation handle of the layer below
    AiModel AS LONG      ' the llm model handle of a local bot
    AiSpec AS STRING     ' the Use string, until it is loaded
    AiPending AS STRING  ' settings given before loading: name=value, each ending in CHR$(0)
    AiError AS STRING    ' "" = the last call worked
    AiQuiet AS LONG      ' -1 = no download progress
END TYPE

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ext_chat_new&& (BYVAL spec AS _OFFSET, BYVAL sl AS _INTEGER64)
    FUNCTION qb_ext_chat_set& (BYVAL h AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL vp AS _OFFSET, BYVAL vl AS _INTEGER64)
    FUNCTION qb_ext_chat_system& (BYVAL h AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ext_chat_add& (BYVAL h AS _INTEGER64, BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ext_chat_image& (BYVAL h AS _INTEGER64, BYVAL pp AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ext_chat_ask& (BYVAL h AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ext_chat_start& (BYVAL h AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ext_chat_more& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_piece&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_last&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_tokens&& (BYVAL h AS _INTEGER64, BYVAL which AS LONG)
    FUNCTION qb_ext_chat_forget& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_history&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_restore& (BYVAL h AS _INTEGER64, BYVAL jp AS _OFFSET, BYVAL jl AS _INTEGER64)
    FUNCTION qb_ext_chat_error&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_info&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_free& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_services&& ()
    FUNCTION qb_ext_chat_tool& (BYVAL h AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL pp AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ext_chat_tool_called& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_tool_name&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_tool_arg&& (BYVAL h AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_ext_chat_tool_args&& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_chat_tool_result& (BYVAL h AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ext_chat_continue& (BYVAL h AS _INTEGER64)
    FUNCTION qb_ext_hub_start& (BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64)
    FUNCTION qb_ext_hub_progress# ()
    FUNCTION qb_ext_hub_total&& ()
    FUNCTION qb_ext_hub_path&& ()
    FUNCTION qb_ext_hub_resolve&& (BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_ext_hub_aliases&& ()
    FUNCTION qb_ml_llm_bot_new&& (BYVAL m AS LONG)
    FUNCTION qb_ml_llm_bot_set& (BYVAL b AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL vp AS _OFFSET, BYVAL vl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_system& (BYVAL b AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_add& (BYVAL b AS _INTEGER64, BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_ask&& (BYVAL b AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_start& (BYVAL b AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_more& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_piece&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_forget& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_history&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_restore& (BYVAL b AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_last&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tokens&& (BYVAL b AS _INTEGER64, BYVAL which AS LONG)
    SUB qb_ml_llm_bot_free (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tool& (BYVAL b AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL pp AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tool_called& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tool_name&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tool_arg&& (BYVAL b AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tool_args&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_tool_result& (BYVAL b AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_continue&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_picture& (BYVAL b AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_serve_open&& (BYVAL port AS LONG, BYVAL lp AS _OFFSET, BYVAL ll AS _INTEGER64, BYVAL kp AS _OFFSET, BYVAL kl AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_ml_llm_serve_address&& (BYVAL s AS _INTEGER64)
    FUNCTION qb_ml_llm_serve_step&& (BYVAL s AS _INTEGER64, BYVAL b AS _INTEGER64, BYVAL wait_ms AS LONG)
    SUB qb_ml_llm_serve_close (BYVAL s AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_example& (BYVAL b AS _INTEGER64, BYVAL qp AS _OFFSET, BYVAL ql AS _INTEGER64, BYVAL ap AS _OFFSET, BYVAL al AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_examples_from&& (BYVAL b AS _INTEGER64, BYVAL pp AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_train_steps&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_train# (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_train_warning&& (BYVAL b AS _INTEGER64)
    FUNCTION qb_ml_llm_bot_save_lora& (BYVAL b AS _INTEGER64, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
END DECLARE

CONST AIX_API = 1
CONST AIX_LOCAL = 2

' ---------------------------------------------------------------- plumbing (hidden)

' The text result of the last qb-ml call, and its error (without stopping the program).
FUNCTION AIx_MlText$ ()
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    n = qb_ml_result_len&&
    IF n <= 0 THEN EXIT FUNCTION
    buffer = SPACE$(n)
    copied = qb_ml_result_copy&&(_OFFSET(buffer), n)
    AIx_MlText$ = LEFT$(buffer, copied)
END FUNCTION

FUNCTION AIx_MlError$ ()
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    n = qb_ml_error_len&&
    IF n <= 0 THEN EXIT FUNCTION
    buffer = SPACE$(n)
    copied = qb_ml_error_copy&&(_OFFSET(buffer), n)
    AIx_MlError$ = LEFT$(buffer, copied)
END FUNCTION

FUNCTION AIx_ExtError$ ()
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    n = qb_ext_error_len&&
    IF n <= 0 THEN EXIT FUNCTION
    buffer = SPACE$(n)
    copied = qb_ext_error_copy&&(_OFFSET(buffer), n)
    AIx_ExtError$ = LEFT$(buffer, copied)
END FUNCTION

' Records the outcome of a call: e$ "" = it worked.
SUB AIx_Set (b AS AI, e AS STRING)
    b.AiError = e
    Core_SetError e
END SUB

' The error of the last call on the layer below.
SUB AIx_Check (b AS AI)
    IF b.AiKind = AIX_API THEN
        AIx_Set b, AIx_ExtError$
    ELSE
        AIx_Set b, AIx_MlError$
    END IF
END SUB

' Lines joined with ", ".
FUNCTION AIx_Lines$ (s AS STRING)
    DIM i AS LONG, out AS STRING, c AS STRING
    FOR i = 1 TO LEN(s)
        c = MID$(s, i, 1)
        IF c = CHR$(10) THEN out = out + ", " ELSE out = out + c
    NEXT
    AIx_Lines$ = out
END FUNCTION

' An environment variable that is set and not empty.
FUNCTION AIx_Has& (nm AS STRING)
    IF LEN(ENVIRON$(nm)) > 0 THEN AIx_Has& = -1
END FUNCTION

' The service to use when the program chose none ("" = none available).
FUNCTION AIx_Default$ ()
    DIM s AS STRING
    s = ENVIRON$("QBNEX_AI")
    IF LEN(s) > 0 THEN
        AIx_Default$ = s
    ELSEIF AIx_Has&("ANTHROPIC_API_KEY") THEN
        AIx_Default$ = "anthropic"
    ELSEIF AIx_Has&("OPENAI_API_KEY") AND AIx_Has&("OPENAI_MODEL") THEN
        AIx_Default$ = "openai:" + ENVIRON$("OPENAI_MODEL")
    ELSEIF AIx_Has&("GOOGLE_API_KEY") OR AIx_Has&("GEMINI_API_KEY") THEN
        AIx_Default$ = "gemini"
    END IF
END FUNCTION

' Whether spec names an online service ("anthropic", "ollama:x", ...).
FUNCTION AIx_IsService& (spec AS STRING)
    DIM svc AS STRING, names AS STRING, p AS LONG
    p = INSTR(spec, ":")
    IF p > 0 THEN svc = LEFT$(spec, p - 1) ELSE svc = spec
    svc = LCASE$(LTRIM$(RTRIM$(svc)))
    IF LEN(svc) < 2 OR svc = "hf" THEN EXIT FUNCTION
    IF qb_ext_chat_services&& > 0 THEN names = Ext_Result$
    names = CHR$(10) + names + CHR$(10)
    IF INSTR(names, CHR$(10) + svc + CHR$(10)) > 0 THEN AIx_IsService& = -1
END FUNCTION

' One setting, sent to the layer below now (0 = refused, the error is set).
FUNCTION AIx_Apply& (b AS AI, nm AS STRING, value AS STRING)
    DIM r AS LONG
    ' the serving settings stay in AiPending, where AI_Serve reads them
    IF nm = "listen" OR nm = "api_key" THEN
        AIx_Apply& = -1
        EXIT FUNCTION
    END IF
    IF nm = "system" THEN
        IF b.AiKind = AIX_API THEN
            r = qb_ext_chat_system&(b.AiHandle, _OFFSET(value), LEN(value))
            AIx_Apply& = (r = 0)
        ELSE
            r = qb_ml_llm_bot_system&(b.AiHandle, _OFFSET(value), LEN(value))
            AIx_Apply& = (r = 1)
        END IF
    ELSEIF nm = "progress" THEN
        b.AiQuiet = (LCASE$(value) = "off")
        AIx_Apply& = -1
    ELSEIF b.AiKind = AIX_API AND AIx_IsTeach&(nm) THEN
        ' an online service is not trained here: bot.Train says so
        AIx_Apply& = -1
        EXIT FUNCTION
    ELSEIF b.AiKind = AIX_API THEN
        r = qb_ext_chat_set&(b.AiHandle, _OFFSET(nm), LEN(nm), _OFFSET(value), LEN(value))
        AIx_Apply& = (r = 0)
    ELSE
        ' the device, quantization and server key settings only matter to some kinds
        IF nm = "device" OR nm = "quantize" OR nm = "key" OR nm = "base_url" OR nm = "timeout" THEN
            AIx_Apply& = -1
            EXIT FUNCTION
        END IF
        r = qb_ml_llm_bot_set&(b.AiHandle, _OFFSET(nm), LEN(nm), _OFFSET(value), LEN(value))
        AIx_Apply& = (r = 1)
    END IF
    AIx_Check b
END FUNCTION

' Whether nm is one of the training settings.
FUNCTION AIx_IsTeach& (nm AS STRING)
    SELECT CASE nm
        CASE "lora_rank", "lora_alpha", "lora_targets", "learning_rate", "batch"
            AIx_IsTeach& = -1
    END SELECT
END FUNCTION

' A setting: kept for later when nothing is loaded yet, else sent now.
SUB AIx_Setting (b AS AI, nm AS STRING, value AS STRING)
    DIM ok AS LONG
    AIx_Set b, ""
    IF b.AiHandle = 0 OR nm = "listen" OR nm = "api_key" THEN
        b.AiPending = b.AiPending + nm + "=" + value + CHR$(0)
        IF nm = "progress" THEN b.AiQuiet = (LCASE$(value) = "off")
        EXIT SUB
    END IF
    ok = AIx_Apply&(b, nm, value)
END SUB

' A value of the pending settings ("" when not set).
FUNCTION AIx_Pending$ (b AS AI, nm AS STRING)
    DIM p AS LONG, q AS LONG, s AS STRING, found AS STRING
    s = b.AiPending
    p = 1
    DO WHILE p <= LEN(s)
        q = INSTR(p, s, CHR$(0))
        IF q = 0 THEN EXIT DO
        IF LEFT$(MID$(s, p, q - p), LEN(nm) + 1) = nm + "=" THEN found = MID$(s, p + LEN(nm) + 1, q - p - LEN(nm) - 1)
        p = q + 1
    LOOP
    AIx_Pending$ = found
END FUNCTION

' Downloads a hf: reference or a short model name; returns the local path ("" on error).
FUNCTION AIx_Fetch$ (b AS AI, ref AS STRING)
    DIM r AS LONG, done AS DOUBLE, shown AS LONG, total AS _INTEGER64, pth AS STRING, nm AS STRING, p AS LONG
    r = qb_ext_hub_start&(_OFFSET(ref), LEN(ref))
    IF r < 0 THEN
        AIx_Set b, AIx_ExtError$
        EXIT FUNCTION
    END IF
    nm = ref
    p = _INSTRREV(nm, "/")
    IF p > 0 THEN nm = MID$(nm, p + 1)
    shown = -1
    DO
        done = qb_ext_hub_progress#
        IF done < 0 OR done >= 1 THEN EXIT DO
        IF qb_ext_hub_path&& > 0 THEN EXIT DO
        IF b.AiQuiet = 0 AND INT(done * 10) > shown THEN
            shown = INT(done * 10)
            total = qb_ext_hub_total&&
            IF total > 0 THEN PRINT "downloading "; nm; ":"; shown * 10; "% of"; INT(total / 1048576); "MB"
        END IF
        _LIMIT 20
    LOOP
    IF qb_ext_hub_path&& > 0 THEN pth = Ext_Result$
    IF LEN(pth) = 0 THEN
        AIx_Set b, AIx_ExtError$
        IF b.AiError = "" THEN AIx_Set b, "the download did not finish"
    END IF
    AIx_Fetch$ = pth
END FUNCTION

' Loads what Use chose (or the default) when it is not loaded yet. -1 = ready.
FUNCTION AIx_Ready& (b AS AI)
    DIM spec AS STRING, h AS _INTEGER64, m AS LONG, pth AS STRING, opts AS STRING
    DIM s AS STRING, p AS LONG, q AS LONG, item AS STRING, e AS LONG, ok AS LONG, saved AS LONG, adapter AS STRING
    IF b.AiHandle <> 0 THEN
        AIx_Ready& = -1
        EXIT FUNCTION
    END IF
    spec = b.AiSpec
    IF LEN(spec) = 0 THEN spec = AIx_Default$
    IF LEN(spec) = 0 AND b.AiModel = 0 THEN
        AIx_Set b, "no AI service chosen: write bot.Use " + CHR$(34) + "qwen-0.5b" + CHR$(34) + " to run a small model on this computer, or set ANTHROPIC_API_KEY, OPENAI_API_KEY or GEMINI_API_KEY"
        EXIT FUNCTION
    END IF
    IF b.AiModel = 0 AND AIx_IsService&(spec) THEN
        h = qb_ext_chat_new&&(_OFFSET(spec), LEN(spec))
        IF h <= 0 THEN
            AIx_Set b, AIx_ExtError$
            EXIT FUNCTION
        END IF
        b.AiKind = AIX_API
        b.AiHandle = h
    ELSE
        m = b.AiModel
        IF m = 0 THEN
            ' "model+folder": the model with the adapter (a skill) trained before
            p = _INSTRREV(spec, "+")
            IF p > 1 AND _FILEEXISTS(spec) = 0 AND _DIREXISTS(spec) = 0 THEN
                adapter = MID$(spec, p + 1)
                spec = LEFT$(spec, p - 1)
            END IF
            pth = spec
            IF qb_ext_hub_resolve&&(_OFFSET(spec), LEN(spec)) > 0 THEN pth = Ext_Result$
            IF LCASE$(LEFT$(pth, 3)) = "hf:" THEN
                pth = AIx_Fetch$(b, pth)
                IF LEN(pth) = 0 THEN EXIT FUNCTION
            END IF
            IF LCASE$(AIx_Pending$(b, "quantize")) = "q8_0" THEN opts = "q8_0"
            IF LEN(AIx_Pending$(b, "device")) THEN opts = opts + " " + LCASE$(AIx_Pending$(b, "device"))
            IF LEN(adapter) THEN opts = opts + " lora=" + adapter
            saved = MLx_Lenient
            MLx_Lenient = -1
            m = LLM_Load&(pth, opts)
            MLx_Lenient = saved
            IF m <= 0 THEN
                ' a bare word that is no file was meant as a model name
                IF pth = spec AND _DIREXISTS(spec) = 0 AND INSTR(spec, "/") = 0 AND INSTR(spec, "\") = 0 AND LCASE$(RIGHT$(spec, 5)) <> ".gguf" THEN
                    AIx_Set b, "unknown model or service " + CHR$(34) + spec + CHR$(34) + ": AI_Models lists the names (" + AIx_ModelNames$ + "), or give a model file or folder"
                ELSE
                    AIx_Set b, LastError$
                END IF
                EXIT FUNCTION
            END IF
            b.AiModel = m
        END IF
        h = qb_ml_llm_bot_new&&(m)
        IF h <= 0 THEN
            AIx_Set b, AIx_MlError$
            EXIT FUNCTION
        END IF
        b.AiKind = AIX_LOCAL
        b.AiHandle = h
    END IF
    ' the settings given before loading
    s = b.AiPending
    p = 1
    DO WHILE p <= LEN(s)
        q = INSTR(p, s, CHR$(0))
        IF q = 0 THEN EXIT DO
        item = MID$(s, p, q - p)
        e = INSTR(item, "=")
        IF e > 0 THEN
            ok = AIx_Apply&(b, LEFT$(item, e - 1), MID$(item, e + 1))
            IF ok = 0 THEN EXIT FUNCTION
        END IF
        p = q + 1
    LOOP
    AIx_Set b, ""
    AIx_Ready& = -1
END FUNCTION

' ---------------------------------------------------------------- choosing

' Who answers: "service", "service:model", "hf:owner/repo/file.gguf", a short
' model name (AI_Models), or a model file or folder on this computer.
' Loading waits for the first question (or bot.Load).
SUB AI_Use (b AS AI, spec AS STRING)
    DIM keep AS STRING, quiet AS LONG, names AS STRING
    keep = b.AiPending
    quiet = b.AiQuiet
    AI_Free b
    b.AiPending = keep
    b.AiQuiet = quiet
    b.AiSpec = LTRIM$(RTRIM$(spec))
    IF INSTR(b.AiSpec, ":") > 2 AND LCASE$(LEFT$(b.AiSpec, 3)) <> "hf:" AND AIx_IsService&(b.AiSpec) = 0 THEN
        ' "word:..." that is not a drive letter, hf: or a known service
        IF INSTR(b.AiSpec, "\") = 0 AND INSTR(b.AiSpec, "/") = 0 THEN
            IF qb_ext_chat_services&& > 0 THEN names = Ext_Result$
            AIx_Set b, "unknown chat service " + CHR$(34) + LEFT$(b.AiSpec, INSTR(b.AiSpec, ":") - 1) + CHR$(34) + "; known: " + AIx_Lines$(names)
            b.AiSpec = ""
            EXIT SUB
        END IF
    END IF
    AIx_Set b, ""
END SUB

' Uses a model already loaded or built with the llm module.
SUB AI_UseModel (b AS AI, model AS LONG)
    DIM keep AS STRING, quiet AS LONG
    keep = b.AiPending
    quiet = b.AiQuiet
    AI_Free b
    b.AiPending = keep
    b.AiQuiet = quiet
    b.AiModel = model
    AIx_Set b, ""
END SUB

' Loads (and downloads) now instead of at the first question.
SUB AI_Load (b AS AI)
    DIM ok AS LONG
    ok = AIx_Ready&(b)
END SUB

' ---------------------------------------------------------------- talking

' Asks and waits for the whole answer ("" on an error: see bot.Error).
FUNCTION AI_Ask$ (b AS AI, txt AS STRING)
    DIM r AS _INTEGER64
    IF AIx_Ready&(b) = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_ask&(b.AiHandle, _OFFSET(txt), LEN(txt)) = 0 THEN AI_Ask$ = Ext_Result$
    ELSE
        r = qb_ml_llm_bot_ask&&(b.AiHandle, _OFFSET(txt), LEN(txt))
        IF r >= 0 THEN AI_Ask$ = AIx_MlText$
    END IF
    AIx_Check b
END FUNCTION

' Starts an answer; read it with bot.More and bot.Piece.
SUB AI_Start (b AS AI, txt AS STRING)
    DIM r AS LONG
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_start&(b.AiHandle, _OFFSET(txt), LEN(txt))
    ELSE
        r = qb_ml_llm_bot_start&(b.AiHandle, _OFFSET(txt), LEN(txt))
    END IF
    AIx_Check b
END SUB

' -1 while a piece of the started answer is waiting (it waits for one
' without using the processor), 0 when the answer is over.
FUNCTION AI_More& (b AS AI)
    DIM r AS LONG
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_more&(b.AiHandle)
    ELSE
        r = qb_ml_llm_bot_more&(b.AiHandle)
    END IF
    IF r = 1 THEN
        AI_More& = -1
    ELSE
        AIx_Check b
    END IF
END FUNCTION

' The next piece of the started answer.
FUNCTION AI_Piece$ (b AS AI)
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_piece&&(b.AiHandle) > 0 THEN AI_Piece$ = Ext_Result$
    ELSE
        IF qb_ml_llm_bot_piece&&(b.AiHandle) > 0 THEN AI_Piece$ = AIx_MlText$
    END IF
END FUNCTION

' Asks and prints the answer as it comes, then a new line.
SUB AI_Say (b AS AI, txt AS STRING)
    AI_Start b, txt
    IF b.AiError = "" THEN
        DO WHILE AI_More&(b)
            PRINT AI_Piece$(b);
        LOOP
        PRINT
    END IF
    IF b.AiError <> "" THEN
        PRINT "[AI error] "; b.AiError
    ELSEIF AI_ToolCalled&(b) THEN
        ' answering a tool takes the loop of bot.ToolCalled and bot.Continue
        PRINT "[AI wants tool "; AI_ToolName$(b); "]"
    END IF
END SUB

' ---------------------------------------------------------------- tools

' Offers the AI a tool it may ask for instead of answering: its name, what it
' does, and its arguments (names separated by commas, each a string, or a
' whole JSON schema starting with "{"). Answer with the loop:
'   a$ = bot.Ask("Does it rain in Chiang Mai?")
'   DO WHILE bot.ToolCalled
'       IF bot.ToolName = "weather" THEN bot.ToolResult "light rain"
'       a$ = bot.Continue
'   LOOP
SUB AI_Tool (b AS AI, nm AS STRING, description AS STRING, OPTIONAL params AS STRING = "")
    DIM r AS LONG
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_tool&(b.AiHandle, _OFFSET(nm), LEN(nm), _OFFSET(description), LEN(description), _OFFSET(params), LEN(params))
    ELSE
        r = qb_ml_llm_bot_tool&(b.AiHandle, _OFFSET(nm), LEN(nm), _OFFSET(description), LEN(description), _OFFSET(params), LEN(params))
    END IF
    AIx_Check b
END SUB

' -1 when the last answer asks for a tool that has no result yet.
FUNCTION AI_ToolCalled& (b AS AI)
    DIM r AS LONG
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_tool_called&(b.AiHandle)
    ELSE
        r = qb_ml_llm_bot_tool_called&(b.AiHandle)
    END IF
    IF r = 1 THEN AI_ToolCalled& = -1
END FUNCTION

' The name of the tool the AI asks for.
FUNCTION AI_ToolName$ (b AS AI)
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_tool_name&&(b.AiHandle) > 0 THEN AI_ToolName$ = Ext_Result$
    ELSE
        IF qb_ml_llm_bot_tool_name&&(b.AiHandle) > 0 THEN AI_ToolName$ = AIx_MlText$
    END IF
END FUNCTION

' One argument of the tool the AI asks for ("" when it gave none).
FUNCTION AI_ToolArg$ (b AS AI, nm AS STRING)
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_tool_arg&&(b.AiHandle, _OFFSET(nm), LEN(nm)) > 0 THEN AI_ToolArg$ = Ext_Result$
    ELSE
        IF qb_ml_llm_bot_tool_arg&&(b.AiHandle, _OFFSET(nm), LEN(nm)) > 0 THEN AI_ToolArg$ = AIx_MlText$
    END IF
END FUNCTION

' All the arguments of the tool the AI asks for, as JSON.
FUNCTION AI_ToolArgs$ (b AS AI)
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_tool_args&&(b.AiHandle) > 0 THEN AI_ToolArgs$ = Ext_Result$
    ELSE
        IF qb_ml_llm_bot_tool_args&&(b.AiHandle) > 0 THEN AI_ToolArgs$ = AIx_MlText$
    END IF
END FUNCTION

' What the tool gave; the next tool the AI asked for (if any) is then the one shown.
SUB AI_ToolResult (b AS AI, txt AS STRING)
    DIM r AS LONG
    IF b.AiHandle = 0 THEN
        AIx_Set b, "no tool call is waiting for a result"
        EXIT SUB
    END IF
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_tool_result&(b.AiHandle, _OFFSET(txt), LEN(txt))
    ELSE
        r = qb_ml_llm_bot_tool_result&(b.AiHandle, _OFFSET(txt), LEN(txt))
    END IF
    AIx_Check b
END SUB

' Sends the tool results and waits for the answer (which may ask for a tool again).
FUNCTION AI_Continue$ (b AS AI)
    DIM r AS _INTEGER64
    IF b.AiHandle = 0 THEN
        AIx_Set b, "no tool call is waiting: ask a question first"
        EXIT FUNCTION
    END IF
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_continue&(b.AiHandle) = 0 THEN AI_Continue$ = Ext_Result$
    ELSE
        r = qb_ml_llm_bot_continue&&(b.AiHandle)
        IF r >= 0 THEN AI_Continue$ = AIx_MlText$
    END IF
    AIx_Check b
END FUNCTION

' The last whole answer.
FUNCTION AI_Last$ (b AS AI)
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_last&&(b.AiHandle) > 0 THEN AI_Last$ = Ext_Result$
    ELSE
        IF qb_ml_llm_bot_last&&(b.AiHandle) > 0 THEN AI_Last$ = AIx_MlText$
    END IF
END FUNCTION

' ---------------------------------------------------------------- serving

' Lets other programs use this local model with OpenAI's chat API
' (POST /v1/chat/completions, GET /v1/models) until ESC is pressed; prints a
' line for each request. Only this computer can connect unless
' bot.Option "listen", "0.0.0.0" is set; bot.Option "api_key" asks for a key.
SUB AI_Serve (b AS AI, OPTIONAL port AS LONG = 9931)
    DIM s AS _INTEGER64, lst AS STRING, k AS STRING, nm AS STRING, l AS STRING, addr AS STRING
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind <> AIX_LOCAL THEN
        AIx_Set b, "only a model on this computer can be served: choose one with bot.Use, such as " + CHR$(34) + "qwen-0.5b" + CHR$(34)
        EXIT SUB
    END IF
    lst = AIx_Pending$(b, "listen")
    k = AIx_Pending$(b, "api_key")
    nm = b.AiSpec
    s = qb_ml_llm_serve_open&&(port, _OFFSET(lst), LEN(lst), _OFFSET(k), LEN(k), _OFFSET(nm), LEN(nm))
    IF s <= 0 THEN
        AIx_Set b, AIx_MlError$
        EXIT SUB
    END IF
    IF qb_ml_llm_serve_address&&(s) > 0 THEN addr = AIx_MlText$
    PRINT "Serving at http://"; addr; "/v1 (press ESC to stop)"
    IF LEN(lst) > 0 AND lst <> "127.0.0.1" AND LCASE$(lst) <> "localhost" AND lst <> "::1" THEN
        IF LEN(k) = 0 THEN
            PRINT "Warning: anyone on your network can use this model; set bot.Option " + CHR$(34) + "api_key" + CHR$(34) + " to ask for a key"
        ELSE
            PRINT "Warning: anyone on your network who has the key can use this model"
        END IF
    END IF
    AIx_Set b, ""
    DO
        IF qb_ml_llm_serve_step&&(s, b.AiHandle, 100) < 0 THEN
            AIx_Set b, AIx_MlError$
            EXIT DO
        END IF
        l = AIx_MlText$
        IF LEN(l) > 0 THEN PRINT l
    LOOP UNTIL INKEY$ = CHR$(27)
    qb_ml_llm_serve_close s
END SUB
' ---------------------------------------------------------------- teaching

' Keeps an example to learn: a question and the answer the model should give
' (under the current System text). bot.Train learns them.
SUB AI_Example (b AS AI, question AS STRING, answer AS STRING)
    DIM r AS LONG
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind <> AIX_LOCAL THEN
        AIx_Set b, "only models on this computer can be trained"
        EXIT SUB
    END IF
    r = qb_ml_llm_bot_example&(b.AiHandle, _OFFSET(question), LEN(question), _OFFSET(answer), LEN(answer))
    AIx_Check b
END SUB

' Reads examples from a file, one a line: {"q": "...", "a": "..."} or
' {"messages": [...]} whose last message is the answer to learn.
SUB AI_ExamplesFrom (b AS AI, pth AS STRING)
    DIM n AS _INTEGER64
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind <> AIX_LOCAL THEN
        AIx_Set b, "only models on this computer can be trained"
        EXIT SUB
    END IF
    n = qb_ml_llm_bot_examples_from&&(b.AiHandle, _OFFSET(pth), LEN(pth))
    AIx_Check b
END SUB

' Learns the examples, going over them epochs times, and prints the loss
' after each pass (lower is better). The model keeps what it learned for the
' rest of the program; bot.SaveSkill keeps it for later. Settings: Option
' "lora_rank" (8), "lora_alpha" (16), "learning_rate" (0.0002), "batch" (4),
' "lora_targets" (q_proj,k_proj,v_proj,o_proj).
SUB AI_Train (b AS AI, OPTIONAL epochs AS LONG = 3)
    DIM steps AS _INTEGER64, e AS LONG, s AS _INTEGER64, loss AS DOUBLE, total AS DOUBLE, t0 AS DOUBLE, took AS DOUBLE
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind <> AIX_LOCAL THEN
        AIx_Set b, "only models on this computer can be trained"
        EXIT SUB
    END IF
    steps = qb_ml_llm_bot_train_steps&&(b.AiHandle)
    IF steps <= 0 THEN
        AIx_Set b, "there is nothing to learn: add examples with bot.Example or bot.ExamplesFrom first"
        EXIT SUB
    END IF
    FOR e = 1 TO epochs
        total = 0
        t0 = TIMER(0.001)
        FOR s = 1 TO steps
            loss = qb_ml_llm_bot_train#(b.AiHandle)
            IF loss < 0 THEN
                AIx_Set b, AIx_MlError$
                EXIT SUB
            END IF
            total = total + loss
            IF e = 1 AND s = 1 AND b.AiQuiet = 0 THEN
                IF qb_ml_llm_bot_train_warning&&(b.AiHandle) > 0 THEN PRINT "Warning: "; AIx_MlText$
                took = TIMER(0.001) - t0
                IF took < 0 THEN took = took + 86400
                PRINT "training"; steps * epochs; "steps, about"; INT(took * steps * epochs + 0.5); "seconds"
            END IF
        NEXT
        IF b.AiQuiet = 0 THEN PRINT "epoch"; e; "of"; epochs; " loss "; LTRIM$(STR$(CSNG(INT(total / steps * 10000 + 0.5) / 10000)))
    NEXT
    AIx_Set b, ""
END SUB

' Writes what Train learned to a folder (PEFT's adapter files); later
' bot.Use "model+folder" loads the model with it.
SUB AI_SaveSkill (b AS AI, folder AS STRING)
    DIM r AS LONG, nm AS STRING
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind <> AIX_LOCAL THEN
        AIx_Set b, "only models on this computer can be trained"
        EXIT SUB
    END IF
    nm = b.AiSpec
    r = qb_ml_llm_bot_save_lora&(b.AiHandle, _OFFSET(folder), LEN(folder), _OFFSET(nm), LEN(nm))
    AIx_Check b
END SUB

' ---------------------------------------------------------------- settings

' What the AI should be or do, for the whole conversation ("" = nothing).
SUB AI_System (b AS AI, txt AS STRING)
    AIx_Setting b, "system", txt
END SUB

' How free the answers are: 0 = the same each time, 1 = varied.
SUB AI_Temperature (b AS AI, v AS DOUBLE)
    AIx_Setting b, "temperature", LTRIM$(STR$(v))
END SUB

' The longest answer, in tokens (pieces of words).
SUB AI_MaxTokens (b AS AI, n AS LONG)
    AIx_Setting b, "max_tokens", LTRIM$(STR$(n))
END SUB

' The API key, when it is not in the environment variable the service reads.
SUB AI_Key (b AS AI, k AS STRING)
    AIx_Setting b, "key", k
END SUB

' The address of the server, for a service on another port or computer.
SUB AI_Server (b AS AI, url AS STRING)
    AIx_Setting b, "base_url", url
END SUB

' How long to wait for an answer, in seconds.
SUB AI_Timeout (b AS AI, seconds AS LONG)
    AIx_Setting b, "timeout", LTRIM$(STR$(seconds))
END SUB

' Any other setting: top_k, top_p, repetition_penalty (a model on this computer:
' 1 is off, 1.1 stops a small model saying the same thing over and over),
' device (cpu/gpu), quantize (q8_0), progress (off),
' for bot.Serve: listen (the address, 0.0.0.0 for the network), api_key,
' and for bot.Train: lora_rank, lora_alpha, lora_targets, learning_rate, batch.
SUB AI_Option (b AS AI, nm AS STRING, value AS STRING)
    DIM n AS STRING
    n = LCASE$(LTRIM$(RTRIM$(nm)))
    ' a misspelled name is reported now, not at the first question
    SELECT CASE n
        CASE "temperature", "max_tokens", "top_k", "top_p", "repetition_penalty", "key", "base_url", "timeout", "device", "quantize", "progress", "listen", "api_key", "lora_rank", "lora_alpha", "lora_targets", "learning_rate", "batch"
            AIx_Setting b, n, value
        CASE ELSE
            AIx_Set b, "unknown setting " + CHR$(34) + nm + CHR$(34) + "; known: temperature, max_tokens, top_k, top_p, repetition_penalty, key, base_url, timeout, device, quantize, progress, listen, api_key, lora_rank, lora_alpha, lora_targets, learning_rate, batch"
    END SELECT
END SUB

' ---------------------------------------------------------------- the conversation

' Attaches a picture (.png .jpg .gif .webp, or an http(s) URL) to the next
' question; call it again for more. A model on this computer takes .png .jpg
' .bmp files, and only one that sees pictures (Gemma 3, 4B or larger, LLaVA 1.5, Qwen2-VL or Qwen2.5-VL).
SUB AI_Image (b AS AI, pth AS STRING)
    DIM r AS LONG
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_image&(b.AiHandle, _OFFSET(pth), LEN(pth))
        AIx_Check b
    ELSE
        r = qb_ml_llm_bot_picture&(b.AiHandle, _OFFSET(pth), LEN(pth))
        AIx_Check b
    END IF
END SUB

' Adds an example line without asking: role "user", or "ai" / "assistant".
SUB AI_Add (b AS AI, role AS STRING, txt AS STRING)
    DIM r AS LONG
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_add&(b.AiHandle, _OFFSET(role), LEN(role), _OFFSET(txt), LEN(txt))
    ELSE
        r = qb_ml_llm_bot_add&(b.AiHandle, _OFFSET(role), LEN(role), _OFFSET(txt), LEN(txt))
    END IF
    AIx_Check b
END SUB

' Forgets the conversation (System and the settings stay).
SUB AI_Forget (b AS AI)
    DIM r AS LONG
    IF b.AiHandle = 0 THEN EXIT SUB
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_forget&(b.AiHandle)
    ELSE
        r = qb_ml_llm_bot_forget&(b.AiHandle)
    END IF
    AIx_Check b
END SUB

' The conversation as JSON, to keep in a file.
FUNCTION AI_History$ (b AS AI)
    IF AIx_Ready&(b) = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_history&&(b.AiHandle) >= 0 THEN AI_History$ = Ext_Result$
    ELSE
        IF qb_ml_llm_bot_history&&(b.AiHandle) >= 0 THEN AI_History$ = AIx_MlText$
    END IF
    AIx_Check b
END FUNCTION

' Puts back a conversation from bot.History.
SUB AI_Restore (b AS AI, json AS STRING)
    DIM r AS LONG
    IF AIx_Ready&(b) = 0 THEN EXIT SUB
    IF b.AiKind = AIX_API THEN
        r = qb_ext_chat_restore&(b.AiHandle, _OFFSET(json), LEN(json))
    ELSE
        r = qb_ml_llm_bot_restore&(b.AiHandle, _OFFSET(json), LEN(json))
    END IF
    AIx_Check b
END SUB

' ---------------------------------------------------------------- about it

' Who answers: "anthropic claude-opus-5-5", or the line about a local model.
FUNCTION AI_Info$ (b AS AI)
    IF b.AiHandle = 0 THEN
        IF b.AiModel <> 0 THEN
            AI_Info$ = AIx_ModelInfo$(b.AiModel)
        ELSEIF LEN(b.AiSpec) > 0 THEN
            AI_Info$ = b.AiSpec
        ELSE
            ' not chosen yet: the service the first question will use
            AI_Info$ = AIx_Default$
        END IF
        EXIT FUNCTION
    END IF
    IF b.AiKind = AIX_API THEN
        IF qb_ext_chat_info&&(b.AiHandle) > 0 THEN AI_Info$ = Ext_Result$
    ELSE
        AI_Info$ = AIx_ModelInfo$(b.AiModel)
    END IF
END FUNCTION

FUNCTION AIx_ModelInfo$ (m AS LONG)
    IF qb_ml_llm_info&&(m) >= 0 THEN AIx_ModelInfo$ = AIx_MlText$
END FUNCTION

' Why the last call failed; "" when it worked.
FUNCTION AI_Error$ (b AS AI)
    AI_Error$ = b.AiError
END FUNCTION

' Tokens the last question used.
FUNCTION AI_TokensIn& (b AS AI)
    AI_TokensIn& = AIx_Tokens&(b, 0)
END FUNCTION

' Tokens the last answer used.
FUNCTION AI_TokensOut& (b AS AI)
    AI_TokensOut& = AIx_Tokens&(b, 1)
END FUNCTION

FUNCTION AIx_Tokens& (b AS AI, which AS LONG)
    DIM n AS _INTEGER64
    IF b.AiHandle = 0 THEN EXIT FUNCTION
    IF b.AiKind = AIX_API THEN
        n = qb_ext_chat_tokens&&(b.AiHandle, which)
    ELSE
        n = qb_ml_llm_bot_tokens&&(b.AiHandle, which)
    END IF
    IF n > 0 THEN AIx_Tokens& = n
END FUNCTION

' Lets go of the conversation (and a model Use loaded). bot.Use starts again.
SUB AI_Free (b AS AI)
    DIM r AS LONG
    IF b.AiHandle <> 0 THEN
        IF b.AiKind = AIX_API THEN
            r = qb_ext_chat_free&(b.AiHandle)
        ELSE
            qb_ml_llm_bot_free b.AiHandle
        END IF
    END IF
    b.AiKind = 0
    b.AiHandle = 0
    b.AiModel = 0
    b.AiSpec = ""
    b.AiPending = ""
    b.AiError = ""
END SUB

' The short model names AI_Models lists, separated by commas.
FUNCTION AIx_ModelNames$ ()
    DIM s AS STRING, out AS STRING, ln AS STRING, p AS LONG
    IF qb_ext_hub_aliases&& > 0 THEN s = Ext_Result$ + CHR$(10)
    DO WHILE LEN(s)
        p = INSTR(s, CHR$(10))
        ln = LEFT$(s, p - 1)
        s = MID$(s, p + 1)
        IF INSTR(ln, " ") THEN ln = LEFT$(ln, INSTR(ln, " ") - 1)
        IF LEN(ln) THEN
            IF LEN(out) THEN out = out + ", "
            out = out + ln
        END IF
    LOOP
    AIx_ModelNames$ = out
END FUNCTION

' ---------------------------------------------------------------- not tied to a bot

' The short names of models to download and the online services, one per line.
FUNCTION AI_Models$ ()
    DIM s AS STRING
    IF qb_ext_hub_aliases&& > 0 THEN s = Ext_Result$
    IF qb_ext_chat_services&& > 0 THEN s = s + CHR$(10) + Ext_Result$
    AI_Models$ = s
END FUNCTION

' Downloads a model ahead of time, showing how far it got; returns its path.
FUNCTION AI_Download$ (ref AS STRING)
    DIM b AS AI, pth AS STRING
    pth = ref
    IF qb_ext_hub_resolve&&(_OFFSET(ref), LEN(ref)) > 0 THEN pth = Ext_Result$
    IF LCASE$(LEFT$(pth, 3)) <> "hf:" THEN
        Core_SetError "not a model to download: " + ref + " (see AI_Models)"
        EXIT FUNCTION
    END IF
    AI_Download$ = AIx_Fetch$(b, pth)
END FUNCTION
