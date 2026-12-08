"""Makes the small reference files the qb-ml language-model tests compare against.

Run once from this folder (it writes next to itself):

    python make_fixtures.py

Needs torch, transformers, tokenizers and regex (no downloads: the model and
the tokenizer are made here from random numbers and a short text).

- tiny_gpt2/: a random GPT-2 (2 layers, 2 heads, 32 dimensions, 101 tokens)
  saved by transformers (config.json + model.safetensors), and parity.safetensors
  with the token ids fed to it, the logits it gave and its greedy continuation.
- bpe/: a byte-level BPE (vocab.json + merges.txt) trained by the tokenizers
  package, and encodings.json with texts and the ids GPT-2's tokenizer code
  gives for them (transformers' GPT2Tokenizer, the tokenizers package and
  OpenAI's original encoder agree on every one, or the script stops).
"""

import json
import os

import torch
from safetensors.torch import save_file
from tokenizers import ByteLevelBPETokenizer
from transformers import GPT2Config, GPT2LMHeadModel, GPT2Tokenizer

HERE = os.path.dirname(os.path.abspath(__file__))


def tiny_gpt2():
    out = os.path.join(HERE, "tiny_gpt2")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(1234)
    config = GPT2Config(
        vocab_size=101,
        n_positions=16,
        n_embd=32,
        n_layer=2,
        n_head=2,
        resid_pdrop=0.0,
        embd_pdrop=0.0,
        attn_pdrop=0.0,
        layer_norm_epsilon=1e-5,
    )
    model = GPT2LMHeadModel(config).eval()
    # GPT-2's own initialization (std 0.02) gives logits so small that almost
    # anything would match; larger random weights make every part count.
    with torch.no_grad():
        for name, p in model.named_parameters():
            if name.endswith("ln_1.weight") or name.endswith("ln_2.weight") or name.endswith("ln_f.weight"):
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    for extra in ("generation_config.json",):
        path = os.path.join(out, extra)
        if os.path.exists(path):
            os.remove(path)

    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6], [60, 50, 40, 30, 20, 10]], dtype=torch.long)
    with torch.no_grad():
        logits = model(ids).logits.float()
        batch_logits = model(batch).logits.float()
        # greedy continuation, one token at a time (no cache, so nothing but the model counts)
        seq = ids.clone()
        for _ in range(5):
            nxt = model(seq).logits[0, -1].argmax()
            seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
    save_file(
        {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
            "greedy": seq.float().contiguous(),
        },
        os.path.join(out, "parity.safetensors"),
    )
    print("tiny_gpt2:", sorted(os.listdir(out)))


CORPUS = """The quick brown fox jumps over the lazy dog. It's 2026, and we've got 3.14159 reasons to code!
Don't panic: they'll say "hello, world" -- or they won't.   Spaces   run  here.
Tabs\tand\nnew lines\n\n  matter too. QBasic PRINT "Hi"; FOR i = 1 TO 10: NEXT i
Numbers 123456 7890 and 1st 2nd 3rd; email me@example.com; path C:\\QB\\BIN.
ภาษาไทย สวัสดีครับ ทดสอบ ตัวอักษร emoji 🙂🚀 café naïve résumé Ⅻ ①②
I'M SHOUTING. You'RE quoting 'single' quotes and he'd, she'll, I'd, we're, they've.
"""


TEXTS = [
    "Hello world",
    " Hello  world ",
    "It's a test, isn't it? I'd say they'll've done.",
    "Don't PANIC'S",
    "line one\nline two\n\n  indented\tTab",
    "trailing spaces   ",
    "   leading spaces",
    "numbers 12345 and 3.14 and 1st",
    "ภาษาไทย สวัสดีครับ",
    "emoji 🙂🚀 and café",
    "Ⅻ ① x²",
    "a<|endoftext|>b",
    "word<|endoftext|> next",
    "",
    " ",
    "\n\n\n",
    "unseen zebra xylophone qwertyuiop",
    "QBasic PRINT \"Hi\"; FOR i = 1 TO 10: NEXT i",
]


class OpenAIEncoder:
    """GPT-2's original encoder.py from OpenAI (the reference every other one copies)."""

    def __init__(self, vocab, merges):
        import regex

        self.encoder = vocab
        self.decoder = {v: k for k, v in vocab.items()}
        bs = list(range(ord("!"), ord("~") + 1)) + list(range(ord("¡"), ord("¬") + 1)) + list(range(ord("®"), ord("ÿ") + 1))
        cs = bs[:]
        n = 0
        for b in range(256):
            if b not in bs:
                bs.append(b)
                cs.append(256 + n)
                n += 1
        self.byte_encoder = dict(zip(bs, map(chr, cs)))
        self.byte_decoder = {v: k for k, v in self.byte_encoder.items()}
        self.ranks = {tuple(m.split()): i for i, m in enumerate(merges)}
        self.pat = regex.compile(r"""'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+""")

    def bpe(self, token):
        word = tuple(token)
        while len(word) > 1:
            pairs = {(word[i], word[i + 1]) for i in range(len(word) - 1)}
            best = min(pairs, key=lambda p: self.ranks.get(p, float("inf")))
            if best not in self.ranks:
                break
            first, second = best
            new, i = [], 0
            while i < len(word):
                if i < len(word) - 1 and word[i] == first and word[i + 1] == second:
                    new.append(first + second)
                    i += 2
                else:
                    new.append(word[i])
                    i += 1
            word = tuple(new)
        return word

    def encode(self, text, special="<|endoftext|>"):
        ids = []
        for k, part in enumerate(text.split(special)):
            if k > 0:
                ids.append(self.encoder[special])
            for token in self.pat.findall(part):
                token = "".join(self.byte_encoder[b] for b in token.encode("utf-8"))
                ids.extend(self.encoder[t] for t in self.bpe(token))
        return ids


def bpe():
    out = os.path.join(HERE, "bpe")
    os.makedirs(out, exist_ok=True)
    tok = ByteLevelBPETokenizer()
    tok.train_from_iterator([CORPUS] * 3, vocab_size=420, min_frequency=2, special_tokens=["<|endoftext|>"])
    tok.save_model(out)
    vocab = os.path.join(out, "vocab.json")
    merges = os.path.join(out, "merges.txt")
    # transformers 5: GPT2Tokenizer runs on the tokenizers library
    hf = GPT2Tokenizer(vocab=vocab, merges=merges)
    raw = ByteLevelBPETokenizer(vocab, merges)
    raw.add_special_tokens(["<|endoftext|>"])
    with open(vocab, encoding="utf-8") as f:
        vocab_map = json.load(f)
    with open(merges, encoding="utf-8") as f:
        merge_lines = [line.rstrip("\n") for line in f if line.strip() and not line.startswith("#version")]
    ref = OpenAIEncoder(vocab_map, merge_lines)
    cases = []
    for t in TEXTS:
        a = hf.encode(t)
        b = raw.encode(t).ids
        c = ref.encode(t)
        if not (a == b == c):
            raise SystemExit(f"the GPT-2 tokenizers disagree on {t!r}: transformers {a}, tokenizers {b}, OpenAI {c}")
        cases.append({"text": t, "ids": a, "decoded": hf.decode(a)})
    with open(os.path.join(out, "encodings.json"), "w", encoding="utf-8") as f:
        json.dump(cases, f, ensure_ascii=False, indent=1)
    print("bpe:", sorted(os.listdir(out)), len(json.load(open(vocab, encoding="utf-8"))), "tokens")


# ------------------------------------------------------------------ decoders

# Configs of real models, cut down to the keys the reader looks at (the values
# are those of the published config.json files).
REAL_CONFIGS = {
    "llama31": {
        "model_type": "llama", "vocab_size": 128256, "hidden_size": 4096, "intermediate_size": 14336,
        "num_hidden_layers": 32, "num_attention_heads": 32, "num_key_value_heads": 8,
        "max_position_embeddings": 131072, "rms_norm_eps": 1e-5, "hidden_act": "silu",
        "rope_theta": 500000.0, "attention_bias": False, "tie_word_embeddings": False,
        "rope_scaling": {"factor": 8.0, "low_freq_factor": 1.0, "high_freq_factor": 4.0,
                         "original_max_position_embeddings": 8192, "rope_type": "llama3"},
    },
    "mistral": {
        "model_type": "mistral", "vocab_size": 32000, "hidden_size": 4096, "intermediate_size": 14336,
        "num_hidden_layers": 32, "num_attention_heads": 32, "num_key_value_heads": 8,
        "max_position_embeddings": 32768, "rms_norm_eps": 1e-5, "hidden_act": "silu",
        "rope_theta": 10000.0, "sliding_window": 4096, "tie_word_embeddings": False,
    },
    "mixtral": {
        "model_type": "mixtral", "vocab_size": 32000, "hidden_size": 4096, "intermediate_size": 14336,
        "num_hidden_layers": 32, "num_attention_heads": 32, "num_key_value_heads": 8,
        "max_position_embeddings": 32768, "rms_norm_eps": 1e-5, "hidden_act": "silu",
        "rope_theta": 1000000.0, "sliding_window": None, "tie_word_embeddings": False,
        "num_local_experts": 8, "num_experts_per_tok": 2,
    },
    "qwen2": {
        "model_type": "qwen2", "vocab_size": 151936, "hidden_size": 896, "intermediate_size": 4864,
        "num_hidden_layers": 24, "num_attention_heads": 14, "num_key_value_heads": 2,
        "max_position_embeddings": 32768, "rms_norm_eps": 1e-6, "hidden_act": "silu",
        "rope_theta": 1000000.0, "sliding_window": 32768, "use_sliding_window": False,
        "tie_word_embeddings": True,
    },
    "qwen3": {
        "model_type": "qwen3", "vocab_size": 151936, "hidden_size": 1024, "intermediate_size": 3072,
        "num_hidden_layers": 28, "num_attention_heads": 16, "num_key_value_heads": 8, "head_dim": 128,
        "max_position_embeddings": 40960, "rms_norm_eps": 1e-6, "hidden_act": "silu",
        "rope_theta": 1000000.0, "sliding_window": None, "use_sliding_window": False,
        "attention_bias": False, "tie_word_embeddings": True,
    },
    "gemma": {
        "model_type": "gemma", "vocab_size": 256000, "hidden_size": 2048, "intermediate_size": 16384,
        "num_hidden_layers": 18, "num_attention_heads": 8, "num_key_value_heads": 1, "head_dim": 256,
        "max_position_embeddings": 8192, "rms_norm_eps": 1e-6, "hidden_act": "gelu",
        "hidden_activation": None, "rope_theta": 10000.0, "attention_bias": False,
    },
    "phi3": {
        "model_type": "phi3", "vocab_size": 32064, "hidden_size": 3072, "intermediate_size": 8192,
        "num_hidden_layers": 32, "num_attention_heads": 32, "num_key_value_heads": 32,
        "max_position_embeddings": 4096, "original_max_position_embeddings": 4096, "rms_norm_eps": 1e-5,
        "hidden_act": "silu", "rope_theta": 10000.0, "rope_scaling": None, "sliding_window": 2047,
        "partial_rotary_factor": 0.5, "tie_word_embeddings": False,
    },
}


def configs():
    from transformers import LlamaConfig
    from transformers.modeling_rope_utils import ROPE_INIT_FUNCTIONS

    out = os.path.join(HERE, "configs")
    os.makedirs(out, exist_ok=True)
    for name, cfg in REAL_CONFIGS.items():
        with open(os.path.join(out, f"{name}.json"), "w", encoding="utf-8") as f:
            json.dump(cfg, f, indent=1)
    c = REAL_CONFIGS["llama31"]
    lc = LlamaConfig(
        hidden_size=c["hidden_size"], num_attention_heads=c["num_attention_heads"],
        num_key_value_heads=c["num_key_value_heads"], max_position_embeddings=c["max_position_embeddings"],
        rope_theta=c["rope_theta"], rope_scaling=c["rope_scaling"],
    )
    inv_freq, attention_factor = ROPE_INIT_FUNCTIONS["llama3"](lc, None)
    if attention_factor != 1.0:
        raise SystemExit(f"llama3 rope gave attention_factor {attention_factor}, expected 1.0")
    with open(os.path.join(out, "llama31_inv_freq.json"), "w", encoding="utf-8") as f:
        json.dump([float(v) for v in inv_freq.float().tolist()], f)
    print("configs:", sorted(os.listdir(out)))


def quant():
    """Random blocks of each GGUF weight type and what gguf-py makes of them."""
    import numpy as np
    from gguf import GGMLQuantizationType as Q
    from gguf.constants import GGML_QUANT_SIZES
    from gguf.quants import dequantize
    from safetensors.numpy import save_file as save_np

    out = os.path.join(HERE, "quant")
    os.makedirs(out, exist_ok=True)
    rng = np.random.default_rng(77)
    # byte offsets of the f16 scales in a block, which must be ordinary numbers
    scale_at = {"q8_0": [0], "q4_0": [0], "q4_k": [0, 2], "q5_k": [0, 2], "q6_k": [208]}
    scale_at.update(LOWBIT_SCALE_AT)
    # new kinds go after the old ones, so the old ones keep their random bytes;
    # gguf-py has no dequantization for Q8_1 and Q8_K, so they are not here
    kinds = {"q8_0": Q.Q8_0, "q4_0": Q.Q4_0, "q4_k": Q.Q4_K, "q5_k": Q.Q5_K, "q6_k": Q.Q6_K, "f16": Q.F16, "bf16": Q.BF16,
             "q4_1": Q.Q4_1, "q5_0": Q.Q5_0, "q5_1": Q.Q5_1, "q2_k": Q.Q2_K, "q3_k": Q.Q3_K, "iq4_nl": Q.IQ4_NL,
             "iq4_xs": Q.IQ4_XS, "iq3_xxs": Q.IQ3_XXS, "iq3_s": Q.IQ3_S, "iq2_xxs": Q.IQ2_XXS, "iq2_xs": Q.IQ2_XS,
             "iq2_s": Q.IQ2_S, "iq1_s": Q.IQ1_S, "iq1_m": Q.IQ1_M}
    tensors = {}
    for name, qt in kinds.items():
        values, size = GGML_QUANT_SIZES[qt]
        if name in ("f16", "bf16"):
            # 3 "blocks" of 32 values from ordinary numbers
            v = (rng.standard_normal(96) * 2).astype(np.float32)
            if name == "f16":
                raw = v.astype(np.float16).view(np.uint8)
            else:
                raw = (v.view(np.uint32) >> 16).astype(np.uint16).view(np.uint8)
        else:
            blocks = rng.integers(0, 256, size=(3, size), dtype=np.uint8)
            for b in range(3):
                for at in scale_at[name]:
                    d = np.float16(rng.uniform(0.01, 0.5) * rng.choice([-1, 1]))
                    blocks[b, at:at + 2] = np.frombuffer(d.tobytes(), dtype=np.uint8)
                if name == "iq1_m":
                    iq1_m_scale(blocks[b], np.float16(rng.uniform(0.01, 0.5) * rng.choice([-1, 1])))
            raw = blocks.reshape(-1)
        want = dequantize(raw.copy(), qt).astype(np.float32).reshape(-1)
        tensors[f"raw.{name}"] = np.ascontiguousarray(raw)
        tensors[f"want.{name}"] = np.ascontiguousarray(want)
    save_np(tensors, os.path.join(out, "blocks.safetensors"))
    print("quant:", sorted(os.listdir(out)))


# byte offsets of the f16 scales in the blocks of the low-bit types (IQ1_M has
# none: its scale is spread over four bytes, see iq1_m_scale)
LOWBIT_SCALE_AT = {"q4_1": [0, 2], "q5_0": [0], "q5_1": [0, 2], "q2_k": [80, 82], "q3_k": [108], "iq4_nl": [0],
                   "iq4_xs": [0], "iq3_xxs": [0], "iq3_s": [0], "iq2_xxs": [0], "iq2_xs": [0], "iq2_s": [0],
                   "iq1_s": [0], "iq1_m": []}


def iq1_m_scale(block, d):
    """Puts the f16 `d` into an IQ1_M block: its four nibbles are the top four
    bits of the four little-endian u16 scale words at bytes 48..56."""
    import numpy as np

    h = int(np.frombuffer(d.tobytes(), dtype=np.uint16)[0])
    for k in range(4):
        at = 49 + 2 * k
        block[at] = (int(block[at]) & 0x0F) | (((h >> (4 * k)) & 0xF) << 4)


def q8_0_logits(model, batch):
    """The logits once every weight matrix has gone through gguf-py's Q8_0 and back
    (what loading with "q8_0" should give). The model is left as it was."""
    import copy

    import numpy as np
    from gguf import GGMLQuantizationType as Q
    from gguf.quants import dequantize, quantize

    q = copy.deepcopy(model)
    with torch.no_grad():
        for _, w in q.named_parameters():
            if w.dim() == 2 and w.shape[1] % 32 == 0:
                a = w.numpy().astype(np.float32)
                w.copy_(torch.from_numpy(dequantize(quantize(a, Q.Q8_0), Q.Q8_0).reshape(a.shape)))
        return q(batch, use_cache=False).logits.float().contiguous()


def tiny_decoders():
    import transformers as tf

    common = dict(
        vocab_size=101, hidden_size=32, num_hidden_layers=2, num_attention_heads=4, num_key_value_heads=2,
        intermediate_size=48, max_position_embeddings=32, head_dim=8, rms_norm_eps=1e-6,
        bos_token_id=1, eos_token_id=2, pad_token_id=0, attention_dropout=0.0,
    )
    families = {
        "llama": (tf.LlamaConfig, tf.LlamaForCausalLM, dict(rope_scaling={
            "rope_type": "llama3", "factor": 4.0, "low_freq_factor": 1.0, "high_freq_factor": 4.0,
            "original_max_position_embeddings": 16})),
        "mistral": (tf.MistralConfig, tf.MistralForCausalLM, dict(sliding_window=6)),
        "qwen2": (tf.Qwen2Config, tf.Qwen2ForCausalLM, dict(tie_word_embeddings=True)),
        "qwen3": (tf.Qwen3Config, tf.Qwen3ForCausalLM, dict()),
        "gemma": (tf.GemmaConfig, tf.GemmaForCausalLM, dict()),
        "phi3": (tf.Phi3Config, tf.Phi3ForCausalLM, dict(partial_rotary_factor=0.5, original_max_position_embeddings=32,
                                                       resid_pdrop=0.0, embd_pdrop=0.0)),
    }
    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    for fam, (cfg_cls, model_cls, extra) in families.items():
        out = os.path.join(HERE, f"tiny_{fam}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(1234)
        config = cfg_cls(**{**common, **extra})
        config._attn_implementation = "eager"
        model = model_cls(config).eval()
        with torch.no_grad():
            for name, p in model.named_parameters():
                if name.endswith("norm.weight"):
                    p.copy_(1.0 + 0.3 * torch.randn_like(p))
                else:
                    p.copy_(0.3 * torch.randn_like(p))
        model.save_pretrained(out, safe_serialization=True)
        path = os.path.join(out, "generation_config.json")
        if os.path.exists(path):
            os.remove(path)
        with torch.no_grad():
            logits = model(ids, use_cache=False).logits.float()
            batch_logits = model(batch, use_cache=False).logits.float()
            seq = ids.clone()
            for _ in range(5):
                nxt = model(seq, use_cache=False).logits[0, -1].argmax()
                seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        parity = {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
            "greedy": seq.float().contiguous(),
        }
        if fam == "llama":
            parity["q8_0_batch_logits"] = q8_0_logits(model, batch)
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_{fam}:", sorted(os.listdir(out)), seq[0, ids.shape[1]:].tolist())


# ------------------------------------------------------------------ tokenizers of the newer families

# The split patterns, character for character as the published tokenizer.json files have them.
LLAMA3_PATTERN = r"""(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}{1,3}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+"""
QWEN2_PATTERN = r"""(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+"""

TOK_CORPUS = """The quick brown fox jumps over the lazy dog. It's 2026, and we've got 3.14159 reasons!
Numbers 1234567890 9876543210 and 1st 2nd 3rd; 1,000,000 dollars. I'M SHOUTING, they'LL see.
ภาษาไทย สวัสดีครับ ทดสอบ ตัวอักษร ภาษาไทย สวัสดีครับ emoji 🙂🚀 🙂 café naïve résumé
line one
line two

  indented\tTab\r\nwindows\r\n\r\n
QBasic PRINT "Hi"; FOR i = 1 TO 10: NEXT i!!
"""

TOK_TEXTS = [
    "Hello world",
    " Hello  world ",
    "It's a test, isn't it? I'D say they'LL've done.",
    "line one\nline two\n\n  indented\tTab",
    "trailing spaces   ",
    "   leading spaces",
    "numbers 1234567890 and 3.14159 and 1st",
    "ภาษาไทย สวัสดีครับ",
    "emoji 🙂🚀 and café",
    "Ⅻ ① x² ½",
    "a\r\n\r\nb  \n  c\n\n\n",
    "",
    "unseen zebra xylophone 日本語 qwertyuiop",
    "QBasic PRINT \"Hi\"; FOR i = 1 TO 10: NEXT i!!\n",
]

BYTE_TOKENS = [f"<0x{b:02X}>" for b in range(256)]


def write_tok(out, tok, config, texts, extra=None):
    """tokenizer.json, tokenizer_config.json and encodings.json (ids without and
    with the special tokens the tokenizer adds, and the decoded text)."""
    os.makedirs(out, exist_ok=True)
    tok.save(os.path.join(out, "tokenizer.json"))
    with open(os.path.join(out, "tokenizer_config.json"), "w", encoding="utf-8") as f:
        json.dump(config, f, ensure_ascii=False, indent=1)
    cases = []
    for t in texts:
        ids = tok.encode(t, add_special_tokens=False).ids
        case = {"text": t, "ids": ids, "prompt_ids": tok.encode(t).ids,
                "decoded": tok.decode(ids, skip_special_tokens=False)}
        if extra:
            case.update(extra(t))
        cases.append(case)
    with open(os.path.join(out, "encodings.json"), "w", encoding="utf-8") as f:
        json.dump(cases, f, ensure_ascii=False, indent=1)
    print(os.path.basename(out) + ":", sorted(os.listdir(out)), tok.get_vocab_size(), "tokens")


def byte_level(pattern, specials, bos):
    from tokenizers import Regex, Tokenizer, decoders, models, normalizers, pre_tokenizers, processors, trainers

    tok = Tokenizer(models.BPE())
    if bos is None:
        tok.normalizer = normalizers.NFC()  # as Qwen2's tokenizer.json has it
    tok.pre_tokenizer = pre_tokenizers.Sequence([
        pre_tokenizers.Split(Regex(pattern), behavior="isolated", invert=False),
        pre_tokenizers.ByteLevel(add_prefix_space=False, use_regex=False),
    ])
    tok.decoder = decoders.ByteLevel()
    trainer = trainers.BpeTrainer(vocab_size=400, special_tokens=specials, show_progress=False,
                                  initial_alphabet=pre_tokenizers.ByteLevel.alphabet())
    tok.train_from_iterator([TOK_CORPUS] * 3, trainer)
    if bos is not None:
        tok.post_processor = processors.TemplateProcessing(single=f"{bos} $A", special_tokens=[(bos, tok.token_to_id(bos))])
    return tok


def spm_bpe_json():
    """A Llama 2 style tokenizer.json: BPE over characters with <0xNN> byte
    tokens, spaces made "▁" by the normalizer, a "▁" put in front."""
    from tokenizers import SentencePieceBPETokenizer, Tokenizer

    sp = SentencePieceBPETokenizer()
    sp.train_from_iterator([TOK_CORPUS] * 3, vocab_size=400, special_tokens=["<unk>", "<s>", "</s>"], show_progress=False)
    j = json.loads(sp.to_str())
    vocab = j["model"]["vocab"]
    # byte tokens right after the special ones, as in Llama 2's vocabulary
    order = sorted(vocab, key=vocab.get)
    order = order[:3] + [b for b in BYTE_TOKENS if b not in vocab] + order[3:]
    vocab = {t: i for i, t in enumerate(order)}
    j["model"]["vocab"] = vocab
    j["model"]["byte_fallback"] = True
    j["model"]["fuse_unk"] = True
    for a in j["added_tokens"]:
        a["id"] = vocab[a["content"]]
    j["normalizer"] = {"type": "Sequence", "normalizers": [
        {"type": "Prepend", "prepend": "▁"},
        {"type": "Replace", "pattern": {"String": " "}, "content": "▁"},
    ]}
    j["pre_tokenizer"] = None
    j["decoder"] = {"type": "Sequence", "decoders": [
        {"type": "Replace", "pattern": {"String": "▁"}, "content": " "},
        {"type": "ByteFallback"}, {"type": "Fuse"},
        {"type": "Strip", "content": " ", "start": 1, "stop": 0},
    ]}
    j["post_processor"] = {"type": "TemplateProcessing",
                           "single": [{"SpecialToken": {"id": "<s>", "type_id": 0}}, {"Sequence": {"id": "A", "type_id": 0}}],
                           "pair": [{"Sequence": {"id": "A", "type_id": 0}}, {"Sequence": {"id": "B", "type_id": 1}}],
                           "special_tokens": {"<s>": {"id": "<s>", "ids": [vocab["<s>"]], "tokens": ["<s>"]}}}
    tok = Tokenizer.from_str(json.dumps(j))
    # the same model behind a Metaspace pre-tokenizer that splits at every "▁"
    m = json.loads(json.dumps(j))
    m["normalizer"] = None
    m["pre_tokenizer"] = {"type": "Metaspace", "replacement": "▁", "prepend_scheme": "first", "split": True}
    m["decoder"] = {"type": "Metaspace", "replacement": "▁", "prepend_scheme": "first", "split": True}
    meta = Tokenizer.from_str(json.dumps(m))

    def extra(t):
        ids = meta.encode(t, add_special_tokens=False).ids
        return {"metaspace_ids": ids, "metaspace_decoded": meta.decode(ids, skip_special_tokens=False)}

    return tok, extra


def spm_scores(out):
    """A SentencePiece BPE model (scores, no merge list) as a GGUF file lists it."""
    import sentencepiece as spm

    os.makedirs(out, exist_ok=True)
    tmp = os.path.join(out, "_train")
    os.makedirs(tmp, exist_ok=True)
    with open(os.path.join(tmp, "corpus.txt"), "w", encoding="utf-8") as f:
        f.write(TOK_CORPUS * 3)
    spm.SentencePieceTrainer.train(
        input=os.path.join(tmp, "corpus.txt"), model_prefix=os.path.join(tmp, "m"), model_type="bpe",
        vocab_size=400, hard_vocab_limit=False, byte_fallback=True, normalization_rule_name="identity",
        remove_extra_whitespaces=False, split_digits=True, allow_whitespace_only_pieces=True,
        character_coverage=1.0, num_threads=1, minloglevel=2)
    sp = spm.SentencePieceProcessor(model_file=os.path.join(tmp, "m.model"))
    tokens = []
    for i in range(sp.get_piece_size()):
        kind = 2 if sp.is_unknown(i) else 3 if sp.is_control(i) else 5 if sp.is_unused(i) else 6 if sp.is_byte(i) else 1
        tokens.append([sp.id_to_piece(i), sp.get_score(i), kind])
    with open(os.path.join(out, "tokens.json"), "w", encoding="utf-8") as f:
        json.dump(tokens, f, ensure_ascii=False, indent=0)
    cases = []
    for t in TOK_TEXTS + ["1,000,000 dollars and more"]:
        ids = sp.encode(t)
        cases.append({"text": t, "ids": ids, "decoded": sp.decode(ids)})
    with open(os.path.join(out, "encodings.json"), "w", encoding="utf-8") as f:
        json.dump(cases, f, ensure_ascii=False, indent=1)
    import shutil

    shutil.rmtree(tmp)
    print(os.path.basename(out) + ":", sorted(os.listdir(out)), len(tokens), "tokens")


def tokenizers_newer():
    llama3 = byte_level(LLAMA3_PATTERN, ["<|begin_of_text|>", "<|end_of_text|>"], "<|begin_of_text|>")
    write_tok(os.path.join(HERE, "tok_llama3"), llama3,
              {"bos_token": "<|begin_of_text|>", "eos_token": "<|end_of_text|>"},
              TOK_TEXTS + ["<|begin_of_text|>Hi<|end_of_text|> next"])
    qwen2 = byte_level(QWEN2_PATTERN, ["<|endoftext|>", "<|im_start|>", "<|im_end|>"], None)
    write_tok(os.path.join(HERE, "tok_qwen2"), qwen2, {"bos_token": None, "eos_token": "<|im_end|>"},
              TOK_TEXTS + ["<|im_start|>user\nHi<|im_end|>\n"])
    tok, extra = spm_bpe_json()
    write_tok(os.path.join(HERE, "tok_spm_bpe"), tok, {"bos_token": "<s>", "eos_token": "</s>", "add_bos_token": True},
              TOK_TEXTS + ["<s>Hi</s> next"], extra)
    spm_scores(os.path.join(HERE, "tok_spm_scores"))


# ------------------------------------------------------------------ GGUF files

# Qwen2.5's chat template, character for character as Qwen2.5-*-Instruct's
# tokenizer_config.json has it (kept here once; every fixture that needs it reads this).
QWEN25_TEMPLATE = r"""{%- if tools %}
    {{- '<|im_start|>system\n' }}
    {%- if messages[0]['role'] == 'system' %}
        {{- messages[0]['content'] }}
    {%- else %}
        {{- 'You are Qwen, created by Alibaba Cloud. You are a helpful assistant.' }}
    {%- endif %}
    {{- "\n\n# Tools\n\nYou may call one or more functions to assist with the user query.\n\nYou are provided with function signatures within <tools></tools> XML tags:\n<tools>" }}
    {%- for tool in tools %}
        {{- "\n" }}
        {{- tool | tojson }}
    {%- endfor %}
    {{- "\n</tools>\n\nFor each function call, return a json object with function name and arguments within <tool_call></tool_call> XML tags:\n<tool_call>\n{\"name\": <function-name>, \"arguments\": <args-json-object>}\n</tool_call><|im_end|>\n" }}
{%- else %}
    {%- if messages[0]['role'] == 'system' %}
        {{- '<|im_start|>system\n' + messages[0]['content'] + '<|im_end|>\n' }}
    {%- else %}
        {{- '<|im_start|>system\nYou are Qwen, created by Alibaba Cloud. You are a helpful assistant.<|im_end|>\n' }}
    {%- endif %}
{%- endif %}
{%- for message in messages %}
    {%- if (message.role == "user") or (message.role == "system" and not loop.first) or (message.role == "assistant" and not message.tool_calls) %}
        {{- '<|im_start|>' + message.role + '\n' + message.content + '<|im_end|>' + '\n' }}
    {%- elif message.role == "assistant" %}
        {{- '<|im_start|>' + message.role }}
        {%- if message.content %}
            {{- '\n' + message.content }}
        {%- endif %}
        {%- for tool_call in message.tool_calls %}
            {%- if tool_call.function is defined %}
                {%- set tool_call = tool_call.function %}
            {%- endif %}
            {{- '\n<tool_call>\n{"name": "' }}
            {{- tool_call.name }}
            {{- '", "arguments": ' }}
            {{- tool_call.arguments | tojson }}
            {{- '}\n</tool_call>' }}
        {%- endfor %}
        {{- '<|im_end|>\n' }}
    {%- elif message.role == "tool" %}
        {%- if (loop.index0 == 0) or (messages[loop.index0 - 1].role != "tool") %}
            {{- '<|im_start|>user' }}
        {%- endif %}
        {{- '\n<tool_response>\n' }}
        {{- message.content }}
        {{- '\n</tool_response>' }}
        {%- if loop.last or (messages[loop.index0 + 1].role != "tool") %}
            {{- '<|im_end|>\n' }}
        {%- endif %}
    {%- endif %}
{%- endfor %}
{%- if add_generation_prompt %}
    {{- '<|im_start|>assistant\n' }}
{%- endif %}
"""

# HF parameter names (inside model.layers.{i}.) -> GGUF tensor names (inside blk.{i}.)
GGUF_LAYER_NAMES = {
    "input_layernorm.weight": "attn_norm.weight",
    "post_attention_layernorm.weight": "ffn_norm.weight",
    "self_attn.q_proj.weight": "attn_q.weight",
    "self_attn.k_proj.weight": "attn_k.weight",
    "self_attn.v_proj.weight": "attn_v.weight",
    "self_attn.o_proj.weight": "attn_output.weight",
    "self_attn.q_proj.bias": "attn_q.bias",
    "self_attn.k_proj.bias": "attn_k.bias",
    "self_attn.v_proj.bias": "attn_v.bias",
    "mlp.gate_proj.weight": "ffn_gate.weight",
    "mlp.up_proj.weight": "ffn_up.weight",
    "mlp.down_proj.weight": "ffn_down.weight",
}


def gguf_permute(w, n_head, n_head_kv):
    """convert_hf_to_gguf.py's LlamaModel.permute: rows of Q/K reordered so the
    rotation pairs neighbouring values (llama.cpp's "llama" rope)."""
    if n_head_kv is not None and n_head != n_head_kv:
        n_head = n_head_kv
    return w.reshape(n_head, 2, w.shape[0] // n_head // 2, *w.shape[1:]).swapaxes(1, 2).reshape(w.shape)


def llama3_rope_factors(cfg):
    """The rope_freqs tensor convert_hf_to_gguf.py writes for llama3 rope scaling
    (each pair's rotation speed is divided by its factor)."""
    import math

    import numpy as np

    p = cfg.rope_parameters
    base, dim = p["rope_theta"], cfg.head_dim
    freqs = 1.0 / (base ** (np.arange(0, dim, 2, dtype=np.float32) / dim))
    factor, low, high, old = p["factor"], p["low_freq_factor"], p["high_freq_factor"], p["original_max_position_embeddings"]
    low_wavelen, high_wavelen = old / low, old / high
    out = []
    for f in freqs:
        wavelen = 2 * math.pi / f
        if wavelen < high_wavelen:
            out.append(1.0)
        elif wavelen > low_wavelen:
            out.append(factor)
        else:
            smooth = (old / wavelen - low) / (high - low)
            out.append(1 / ((1 - smooth) / factor + smooth))
    return np.array(out, dtype=np.float32)


def gguf_files():
    """tiny_llama as F32, Q8_0 and Q4_0 GGUF files and tiny_qwen2 as F16, with
    their tokenizers, and the logits of the same models in transformers with
    the weights each file really holds (quantized and back)."""
    import copy

    import gguf
    import numpy as np
    import transformers as tf
    from gguf import GGMLQuantizationType as Q
    from gguf.quants import dequantize, quantize

    out = os.path.join(HERE, "gguf")
    os.makedirs(out, exist_ok=True)
    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)

    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    with open(os.path.join(HERE, "tok_qwen2", "tokenizer.json"), encoding="utf-8") as f:
        qwen_tok = json.load(f)
    qwen_vocab = qwen_tok["model"]["vocab"]
    for a in qwen_tok["added_tokens"]:
        qwen_vocab[a["content"]] = a["id"]
    qwen_list = [None] * (max(qwen_vocab.values()) + 1)
    for t, i in qwen_vocab.items():
        qwen_list[i] = t
    added = {a["content"] for a in qwen_tok["added_tokens"]}
    qwen_types = [3 if t in added else 1 for t in qwen_list]
    qwen_merges = [m if isinstance(m, str) else " ".join(m) for m in qwen_tok["model"]["merges"]]

    def stored(w, qt):
        """(array to write, raw dtype, what the file gives back as f32)."""
        a = w.detach().numpy().astype(np.float32)
        if a.ndim == 1:
            return a, None, a  # norms and biases stay f32, as the converter keeps them
        if qt == Q.F16:
            h = a.astype(np.float16)
            return h, None, h.astype(np.float32)
        if qt in (Q.Q8_0, Q.Q4_0) and a.shape[1] % 32 == 0:
            q = quantize(a, qt)
            return q, qt, dequantize(q, qt).reshape(a.shape).astype(np.float32)
        return a, None, a  # rows that are not whole blocks stay f32

    def write(fam, suffix, qt, model, tokenizer):
        cfg = model.config
        path = os.path.join(out, f"tiny_{fam}_{suffix}.gguf")
        w = gguf.GGUFWriter(path, fam)
        w.add_name(f"tiny {fam}")
        w.add_context_length(cfg.max_position_embeddings)
        w.add_embedding_length(cfg.hidden_size)
        w.add_block_count(cfg.num_hidden_layers)
        w.add_feed_forward_length(cfg.intermediate_size)
        w.add_head_count(cfg.num_attention_heads)
        w.add_head_count_kv(cfg.num_key_value_heads)
        w.add_layer_norm_rms_eps(cfg.rms_norm_eps)
        w.add_key_length(cfg.head_dim)
        w.add_value_length(cfg.head_dim)
        w.add_rope_freq_base(cfg.rope_parameters["rope_theta"])
        w.add_rope_dimension_count(cfg.head_dim)
        w.add_vocab_size(cfg.vocab_size)
        tokenizer(w)
        ref = copy.deepcopy(model)
        params = dict(ref.named_parameters())
        tensors = []
        with torch.no_grad():
            for name, p in params.items():
                if name == "lm_head.weight" and cfg.tie_word_embeddings:
                    continue
                if name == "model.embed_tokens.weight":
                    gname = "token_embd.weight"
                elif name == "model.norm.weight":
                    gname = "output_norm.weight"
                elif name == "lm_head.weight":
                    gname = "output.weight"
                else:
                    i, rest = name[len("model.layers."):].split(".", 1)
                    gname = f"blk.{i}.{GGUF_LAYER_NAMES[rest]}"
                arr, raw, back = stored(p, qt)
                p.copy_(torch.from_numpy(back))
                if fam == "llama" and rest_is(name, ("self_attn.q_proj.weight", "self_attn.k_proj.weight")):
                    kv = cfg.num_key_value_heads if "k_proj" in name else None
                    arr = gguf_permute(arr, cfg.num_attention_heads, kv)
                tensors.append((gname, np.ascontiguousarray(arr), raw))
        if fam == "llama":
            tensors.append(("rope_freqs.weight", llama3_rope_factors(cfg), None))
        for gname, arr, raw in tensors:
            w.add_tensor(gname, arr, raw_dtype=raw)
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        with torch.no_grad():
            parity = {
                "ids": ids.float().contiguous(),
                "logits": ref(ids, use_cache=False).logits.float().contiguous(),
                "batch": batch.float().contiguous(),
                "batch_logits": ref(batch, use_cache=False).logits.float().contiguous(),
            }
        save_file(parity, os.path.join(out, f"parity_{fam}_{suffix}.safetensors"))

    def rest_is(name, suffixes):
        return any(name.endswith(s) for s in suffixes)

    def spm_tokenizer(w):
        w.add_tokenizer_model("llama")
        w.add_token_list([t[0] for t in spm_tokens])
        w.add_token_scores([float(t[1]) for t in spm_tokens])
        w.add_token_types([int(t[2]) for t in spm_tokens])
        w.add_bos_token_id(1)
        w.add_eos_token_id(2)
        w.add_add_bos_token(True)

    def qwen_tokenizer(w):
        w.add_tokenizer_model("gpt2")
        w.add_tokenizer_pre("qwen2")
        w.add_token_list(qwen_list)
        w.add_token_types(qwen_types)
        w.add_token_merges(qwen_merges)
        w.add_eos_token_id(qwen_vocab["<|im_end|>"])
        w.add_eot_token_id(qwen_vocab["<|im_end|>"])
        w.add_add_bos_token(False)
        w.add_chat_template(QWEN25_TEMPLATE)

    def load(fam, cls):
        m = cls.from_pretrained(os.path.join(HERE, f"tiny_{fam}"), attn_implementation="eager").eval()
        # the tokenizers written with these files have 400 tokens: the model
        # gets as many rows, or a chat through the file's own tokenizer makes
        # token numbers the model cannot read
        torch.manual_seed(400)
        m.resize_token_embeddings(400, mean_resizing=False)
        return m.float()

    llama = load("llama", tf.LlamaForCausalLM)
    for suffix, qt in (("f32", Q.F32), ("q8_0", Q.Q8_0), ("q4_0", Q.Q4_0)):
        write("llama", suffix, qt, llama, spm_tokenizer)
    write("qwen2", "f16", Q.F16, load("qwen2", tf.Qwen2ForCausalLM), qwen_tokenizer)
    with open(os.path.join(out, "meta.json"), "w", encoding="utf-8") as f:
        json.dump({"tiny_qwen2_f16.gguf": {"general.architecture": "qwen2", "tokenizer.chat_template": QWEN25_TEMPLATE},
                   "tiny_llama_f32.gguf": {"general.architecture": "llama"}}, f, ensure_ascii=False, indent=1)
    print("gguf:", [(n, os.path.getsize(os.path.join(out, n))) for n in sorted(os.listdir(out))])


# The chat templates five model families ship in tokenizer_config.json, copied verbatim

LLAMA31_TEMPLATE = r"""{{- bos_token }}
{%- if custom_tools is defined %}
    {%- set tools = custom_tools %}
{%- endif %}
{%- if not tools_in_user_message is defined %}
    {%- set tools_in_user_message = true %}
{%- endif %}
{%- if not date_string is defined %}
    {%- set date_string = "26 Jul 2024" %}
{%- endif %}
{%- if not tools is defined %}
    {%- set tools = none %}
{%- endif %}

{#- This block extracts the system message, so we can slot it into the right place. #}
{%- if messages[0]['role'] == 'system' %}
    {%- set system_message = messages[0]['content']|trim %}
    {%- set messages = messages[1:] %}
{%- else %}
    {%- set system_message = "" %}
{%- endif %}

{#- System message + builtin tools #}
{{- "<|start_header_id|>system<|end_header_id|>\n\n" }}
{%- if builtin_tools is defined or tools is not none %}
    {{- "Environment: ipython\n" }}
{%- endif %}
{%- if builtin_tools is defined %}
    {{- "Tools: " + builtin_tools | reject('equalto', 'code_interpreter') | join(", ") + "\n\n"}}
{%- endif %}
{{- "Cutting Knowledge Date: December 2023\n" }}
{{- "Today Date: " + date_string + "\n\n" }}
{%- if tools is not none and not tools_in_user_message %}
    {{- "You have access to the following functions. To call a function, please respond with JSON for a function call." }}
    {{- 'Respond in the format {"name": function name, "parameters": dictionary of argument name and its value}.' }}
    {{- "Do not use variables.\n\n" }}
    {%- for t in tools %}
        {{- t | tojson(indent=4) }}
        {{- "\n\n" }}
    {%- endfor %}
{%- endif %}
{{- system_message }}
{{- "<|eot_id|>" }}

{#- Custom tools are passed in a user message with some extra guidance #}
{%- if tools_in_user_message and not tools is none %}
    {#- Extract the first user message so we can plug it in here #}
    {%- if messages | length != 0 %}
        {%- set first_user_message = messages[0]['content']|trim %}
        {%- set messages = messages[1:] %}
    {%- else %}
        {{- raise_exception("Cannot put tools in the first user message when there's no first user message!") }}
{%- endif %}
    {{- '<|start_header_id|>user<|end_header_id|>\n\n' -}}
    {{- "Given the following functions, please respond with a JSON for a function call " }}
    {{- "with its proper arguments that best answers the given prompt.\n\n" }}
    {{- 'Respond in the format {"name": function name, "parameters": dictionary of argument name and its value}.' }}
    {{- "Do not use variables.\n\n" }}
    {%- for t in tools %}
        {{- t | tojson(indent=4) }}
        {{- "\n\n" }}
    {%- endfor %}
    {{- first_user_message + "<|eot_id|>"}}
{%- endif %}

{%- for message in messages %}
    {%- if not (message.role == 'ipython' or message.role == 'tool' or 'tool_calls' in message) %}
        {{- '<|start_header_id|>' + message['role'] + '<|end_header_id|>\n\n'+ message['content'] | trim + '<|eot_id|>' }}
    {%- elif 'tool_calls' in message %}
        {%- if not message.tool_calls|length == 1 %}
            {{- raise_exception("This model only supports single tool-calls at once!") }}
        {%- endif %}
        {%- set tool_call = message.tool_calls[0].function %}
        {%- if builtin_tools is defined and tool_call.name in builtin_tools %}
            {{- '<|start_header_id|>assistant<|end_header_id|>\n\n' -}}
            {{- "<|python_tag|>" + tool_call.name + ".call(" }}
            {%- for arg_name, arg_val in tool_call.arguments | items %}
                {{- arg_name + '="' + arg_val + '"' }}
                {%- if not loop.last %}
                    {{- ", " }}
                {%- endif %}
                {%- endfor %}
            {{- ")" }}
        {%- else  %}
            {{- '<|start_header_id|>assistant<|end_header_id|>\n\n' -}}
            {{- '{"name": "' + tool_call.name + '", ' }}
            {{- '"parameters": ' }}
            {{- tool_call.arguments | tojson }}
            {{- "}" }}
        {%- endif %}
        {%- if builtin_tools is defined %}
            {#- This means we're in ipython mode #}
            {{- "<|eom_id|>" }}
        {%- else %}
            {{- "<|eot_id|>" }}
        {%- endif %}
    {%- elif message.role == "tool" or message.role == "ipython" %}
        {{- "<|start_header_id|>ipython<|end_header_id|>\n\n" }}
        {%- if message.content is mapping or message.content is iterable %}
            {{- message.content | tojson }}
        {%- else %}
            {{- message.content }}
        {%- endif %}
        {{- "<|eot_id|>" }}
    {%- endif %}
{%- endfor %}
{%- if add_generation_prompt %}
    {{- '<|start_header_id|>assistant<|end_header_id|>\n\n' }}
{%- endif %}
"""

MISTRAL_V03_TEMPLATE = r"""{%- if messages[0]["role"] == "system" %}
    {%- set system_message = messages[0]["content"] %}
    {%- set loop_messages = messages[1:] %}
{%- else %}
    {%- set loop_messages = messages %}
{%- endif %}
{%- if not tools is defined %}
    {%- set tools = none %}
{%- endif %}
{%- set user_messages = loop_messages | selectattr("role", "equalto", "user") | list %}

{#- This block checks for alternating user/assistant messages, skipping tool calling messages #}
{%- set ns = namespace() %}
{%- set ns.index = 0 %}
{%- for message in loop_messages %}
    {%- if not (message.role == "tool" or message.role == "tool_results" or (message.tool_calls is defined and message.tool_calls is not none)) %}
        {%- if (message["role"] == "user") != (ns.index % 2 == 0) %}
            {{- raise_exception("After the optional system message, conversation roles must alternate user/assistant/user/assistant/...") }}
        {%- endif %}
        {%- set ns.index = ns.index + 1 %}
    {%- endif %}
{%- endfor %}

{{- bos_token }}
{%- for message in loop_messages %}
    {%- if message["role"] == "user" %}
        {%- if tools is not none and (message == user_messages[-1]) %}
            {{- "[AVAILABLE_TOOLS] [" }}
            {%- for tool in tools %}
                {%- set tool = tool.function %}
                {{- '{"type": "function", "function": {' }}
                {%- for key, val in tool.items() if key != "return" %}
                    {%- if val is string %}
                        {{- '"' + key + '": "' + val + '"' }}
                    {%- else %}
                        {{- '"' + key + '": ' + val|tojson }}
                    {%- endif %}
                    {%- if not loop.last %}
                        {{- ", " }}
                    {%- endif %}
                {%- endfor %}
                {{- "}}" }}
                {%- if not loop.last %}
                    {{- ", " }}
                {%- else %}
                    {{- "]" }}
                {%- endif %}
            {%- endfor %}
            {{- "[/AVAILABLE_TOOLS]" }}
            {%- endif %}
        {%- if loop.last and system_message is defined %}
            {{- "[INST] " + system_message + "\n\n" + message["content"] + "[/INST]" }}
        {%- else %}
            {{- "[INST] " + message["content"] + "[/INST]" }}
        {%- endif %}
    {%- elif message.tool_calls is defined and message.tool_calls is not none %}
        {{- "[TOOL_CALLS] [" }}
        {%- for tool_call in message.tool_calls %}
            {%- set out = tool_call.function|tojson %}
            {{- out[:-1] }}
            {%- if not tool_call.id is defined or tool_call.id|length != 9 %}
                {{- raise_exception("Tool call IDs should be alphanumeric strings with length 9!") }}
            {%- endif %}
            {{- ', "id": "' + tool_call.id + '"}' }}
            {%- if not loop.last %}
                {{- ", " }}
            {%- else %}
                {{- "]" + eos_token }}
            {%- endif %}
        {%- endfor %}
    {%- elif message["role"] == "assistant" %}
        {{- " " + message["content"]|trim + eos_token}}
    {%- elif message["role"] == "tool_results" or message["role"] == "tool" %}
        {%- if message.content is defined and message.content.content is defined %}
            {%- set content = message.content.content %}
        {%- else %}
            {%- set content = message.content %}
        {%- endif %}
        {{- '[TOOL_RESULTS] {"content": ' + content|string + ", " }}
        {%- if not message.tool_call_id is defined or message.tool_call_id|length != 9 %}
            {{- raise_exception("Tool call IDs should be alphanumeric strings with length 9!") }}
        {%- endif %}
        {{- '"call_id": "' + message.tool_call_id + '"}[/TOOL_RESULTS]' }}
    {%- else %}
        {{- raise_exception("Only user and assistant roles are supported, with the exception of an initial optional system message!") }}
    {%- endif %}
{%- endfor %}
"""

GEMMA_TEMPLATE = r"""{{ bos_token }}{% if messages[0]['role'] == 'system' %}{{ raise_exception('System role not supported') }}{% endif %}{% for message in messages %}{% if (message['role'] == 'user') != (loop.index0 % 2 == 0) %}{{ raise_exception('Conversation roles must alternate user/assistant/user/assistant/...') }}{% endif %}{% if (message['role'] == 'assistant') %}{% set role = 'model' %}{% else %}{% set role = message['role'] %}{% endif %}{{ '<start_of_turn>' + role + '
' + message['content'] | trim + '<end_of_turn>
' }}{% endfor %}{% if add_generation_prompt %}{{'<start_of_turn>model
'}}{% endif %}"""

PHI3_TEMPLATE = r"""{% for message in messages %}{% if message['role'] == 'system' %}{{'<|system|>
' + message['content'] + '<|end|>
'}}{% elif message['role'] == 'user' %}{{'<|user|>
' + message['content'] + '<|end|>
'}}{% elif message['role'] == 'assistant' %}{{'<|assistant|>
' + message['content'] + '<|end|>
'}}{% endif %}{% endfor %}{% if add_generation_prompt %}{{ '<|assistant|>
' }}{% else %}{{ eos_token }}{% endif %}"""

CHAT_CASES = [
    [{"role": "user", "content": "Hello there!"}],
    [{"role": "system", "content": "  Be brief.  "},
     {"role": "user", "content": "What is 2 + 2?"}],
    [{"role": "system", "content": "You answer in Thai."},
     {"role": "user", "content": "Say hi."},
     {"role": "assistant", "content": " สวัสดีครับ \n"},
     {"role": "user", "content": "And \"bye\"?\nThanks."}],
    [{"role": "user", "content": "Hi"},
     {"role": "assistant", "content": "Hello!"},
     {"role": "user", "content": "Bye"}],
]


def chat_templates():
    """templates/<family>.json: a real chat template, its special tokens and what
    transformers' apply_chat_template makes of a few conversations (or the error
    the template raises, for conversations the family does not accept)."""
    from transformers import PreTrainedTokenizerFast

    out = os.path.join(HERE, "templates")
    os.makedirs(out, exist_ok=True)
    families = {
        "qwen25": (QWEN25_TEMPLATE, None, "<|im_end|>", {}),
        "llama31": (LLAMA31_TEMPLATE, "<|begin_of_text|>", "<|eot_id|>", {"date_string": "26 Jul 2024"}),
        "mistral_v03": (MISTRAL_V03_TEMPLATE, "<s>", "</s>", {}),
        "gemma": (GEMMA_TEMPLATE, "<bos>", "<eos>", {}),
        "phi3": (PHI3_TEMPLATE, "<s>", "<|endoftext|>", {}),
    }
    for name, (template, bos, eos, extra) in families.items():
        for var in extra:
            assert var in template, f"{name} does not use {var}"
        tok = PreTrainedTokenizerFast(tokenizer_file=os.path.join(HERE, "tok_qwen2", "tokenizer.json"),
                                      bos_token=bos, eos_token=eos)
        cases = []
        for messages in CHAT_CASES:
            for gen in (False, True):
                case = {"messages": messages, "add_generation_prompt": gen}
                try:
                    case["want"] = tok.apply_chat_template(messages, chat_template=template, tokenize=False,
                                                           add_generation_prompt=gen, **extra)
                except Exception as e:  # the template's own raise_exception
                    case["error"] = str(e)
                cases.append(case)
        doc = {"template": template, "bos_token": bos, "eos_token": eos, "extra": extra, "cases": cases}
        with open(os.path.join(out, name + ".json"), "w", encoding="utf-8", newline="\n") as f:
            json.dump(doc, f, ensure_ascii=False, indent=1)
        print("templates/" + name + ".json:", sum("want" in c for c in cases), "rendered,",
              sum("error" in c for c in cases), "errors")


def tiny_mixtral():
    """A mixture of experts (4 experts, 2 per token) the size of the other tiny
    decoders, as a Hugging Face folder and as an F32 GGUF file with the experts
    stacked into 3-axis tensors, as llama.cpp's converter writes them."""
    import gguf
    import numpy as np
    import transformers as tf

    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    out = os.path.join(HERE, "tiny_mixtral")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(1234)
    config = tf.MixtralConfig(
        vocab_size=101, hidden_size=32, num_hidden_layers=2, num_attention_heads=4, num_key_value_heads=2,
        intermediate_size=48, max_position_embeddings=32, head_dim=8, rms_norm_eps=1e-6,
        bos_token_id=1, eos_token_id=2, pad_token_id=0, attention_dropout=0.0,
        num_local_experts=4, num_experts_per_tok=2, sliding_window=None, router_jitter_noise=0.0,
    )
    config._attn_implementation = "eager"
    model = tf.MixtralForCausalLM(config).eval()
    # the same weights as the other tiny decoders: norms near 1, the rest 0.3 * randn
    with torch.no_grad():
        for name, p in model.named_parameters():
            if name.endswith("norm.weight"):
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    path = os.path.join(out, "generation_config.json")
    if os.path.exists(path):
        os.remove(path)

    def margin(x):
        # how far the last chosen expert is from the first one left out, so a
        # rounding difference cannot change which experts a token gets
        logits = model(x, use_cache=False, output_router_logits=True).router_logits
        gaps = []
        for r in logits:
            p = torch.softmax(r.float(), dim=-1).sort(dim=-1, descending=True).values
            gaps.append((p[:, 1] - p[:, 2]).min().item())
        return min(gaps)

    with torch.no_grad():
        logits = model(ids, use_cache=False).logits.float()
        batch_logits = model(batch, use_cache=False).logits.float()
        seq = ids.clone()
        for _ in range(5):
            nxt = model(seq, use_cache=False).logits[0, -1].argmax()
            seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        gap = min(margin(ids), margin(batch), margin(seq))
    parity = {
        "ids": ids.float().contiguous(),
        "logits": logits.contiguous(),
        "batch": batch.float().contiguous(),
        "batch_logits": batch_logits.contiguous(),
        "greedy": seq.float().contiguous(),
    }
    save_file(parity, os.path.join(out, "parity.safetensors"))
    print("tiny_mixtral:", sorted(os.listdir(out)), seq[0, ids.shape[1]:].tolist(), f"smallest router margin {gap:.2e}")

    # GGUF: llama.cpp keeps Mixtral under the "llama" architecture with expert counts
    gdir = os.path.join(HERE, "gguf")
    os.makedirs(gdir, exist_ok=True)
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    gpath = os.path.join(gdir, "tiny_mixtral_f32.gguf")
    w = gguf.GGUFWriter(gpath, "llama")
    w.add_name("tiny mixtral")
    w.add_context_length(config.max_position_embeddings)
    w.add_embedding_length(config.hidden_size)
    w.add_block_count(config.num_hidden_layers)
    w.add_feed_forward_length(config.intermediate_size)
    w.add_head_count(config.num_attention_heads)
    w.add_head_count_kv(config.num_key_value_heads)
    w.add_layer_norm_rms_eps(config.rms_norm_eps)
    w.add_key_length(config.head_dim)
    w.add_value_length(config.head_dim)
    w.add_rope_freq_base(config.rope_parameters["rope_theta"])
    w.add_rope_dimension_count(config.head_dim)
    w.add_vocab_size(config.vocab_size)
    w.add_expert_count(config.num_local_experts)
    w.add_expert_used_count(config.num_experts_per_tok)
    w.add_tokenizer_model("llama")
    w.add_token_list([t[0] for t in spm_tokens])
    w.add_token_scores([float(t[1]) for t in spm_tokens])
    w.add_token_types([int(t[2]) for t in spm_tokens])
    w.add_bos_token_id(1)
    w.add_eos_token_id(2)
    w.add_add_bos_token(True)
    sd = {k: v.detach().float().numpy() for k, v in model.state_dict().items()}
    ffn = config.intermediate_size
    tensors = [("token_embd.weight", sd["model.embed_tokens.weight"])]
    for i in range(config.num_hidden_layers):
        p = f"model.layers.{i}."
        b = f"blk.{i}."
        tensors += [
            (b + "attn_norm.weight", sd[p + "input_layernorm.weight"]),
            (b + "attn_q.weight", gguf_permute(sd[p + "self_attn.q_proj.weight"], config.num_attention_heads, None)),
            (b + "attn_k.weight", gguf_permute(sd[p + "self_attn.k_proj.weight"], config.num_attention_heads, config.num_key_value_heads)),
            (b + "attn_v.weight", sd[p + "self_attn.v_proj.weight"]),
            (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
            (b + "ffn_norm.weight", sd[p + "post_attention_layernorm.weight"]),
        ]
        if p + "mlp.experts.gate_up_proj" in sd:
            gate_up, down = sd[p + "mlp.experts.gate_up_proj"], sd[p + "mlp.experts.down_proj"]
            gate, up = gate_up[:, :ffn], gate_up[:, ffn:]
            router = sd[p + "mlp.gate.weight"]
        else:
            e = range(config.num_local_experts)
            gate = np.stack([sd[p + f"block_sparse_moe.experts.{j}.w1.weight"] for j in e])
            up = np.stack([sd[p + f"block_sparse_moe.experts.{j}.w3.weight"] for j in e])
            down = np.stack([sd[p + f"block_sparse_moe.experts.{j}.w2.weight"] for j in e])
            router = sd[p + "block_sparse_moe.gate.weight"]
        tensors += [
            (b + "ffn_gate_inp.weight", router),
            (b + "ffn_gate_exps.weight", gate),
            (b + "ffn_up_exps.weight", up),
            (b + "ffn_down_exps.weight", down),
        ]
    tensors += [("output_norm.weight", sd["model.norm.weight"]), ("output.weight", sd["lm_head.weight"])]
    for name, arr in tensors:
        w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()
    print("gguf/tiny_mixtral_f32.gguf:", os.path.getsize(gpath), "bytes; HF tensors:",
          sorted(k for k in sd if k.startswith("model.layers.0.") and "attn" not in k and "norm" not in k))


def rope_scaling():
    """tiny_llama with each of transformers' other rope scalings (linear, dynamic,
    yarn, longrope), trained context 16 and run at 40 so the stretching is in use.
    Each folder's parity.safetensors holds the 40 ids, their logits in one pass,
    the logits of a prompt of 4 then one token at a time through transformers'
    cache (`cached_logits`; for dynamic and longrope transformers changes the
    rotation of new positions once past 16 while the cached keys keep theirs, so
    these differ from the one-pass logits), and a batch of two rows of 7.
    Dynamic scaling stretches past max_position_embeddings (not
    original_max_position_embeddings, which transformers ignores for it), so
    that one has max_position_embeddings 16; the others 64."""
    import transformers as tf

    common = dict(
        vocab_size=101, hidden_size=32, num_hidden_layers=2, num_attention_heads=4, num_key_value_heads=2,
        intermediate_size=48, head_dim=8, rms_norm_eps=1e-6, rope_theta=10000.0,
        bos_token_id=1, eos_token_id=2, pad_token_id=0, attention_dropout=0.0,
    )
    variants = {
        "linear": dict(max_position_embeddings=64, rope_scaling={"rope_type": "linear", "factor": 4.0}),
        "dynamic": dict(max_position_embeddings=16, rope_scaling={"rope_type": "dynamic", "factor": 4.0}),
        # mscale and mscale_all_dim as DeepSeek writes them, so the attention factor is their ratio
        "yarn": dict(max_position_embeddings=64, rope_scaling={
            "rope_type": "yarn", "factor": 4.0, "original_max_position_embeddings": 16,
            "mscale": 1.0, "mscale_all_dim": 0.5}),
        # no factor: transformers takes max_position_embeddings / original (4)
        "longrope": dict(max_position_embeddings=64, rope_scaling={
            "rope_type": "longrope", "original_max_position_embeddings": 16,
            "short_factor": [1.0, 1.1, 1.3, 1.6], "long_factor": [1.0, 2.0, 4.0, 8.0]}),
    }
    g = torch.Generator().manual_seed(4040)
    ids = torch.randint(0, 101, (1, 40), generator=g)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    for name, extra in variants.items():
        out = os.path.join(HERE, f"tiny_llama_rope_{name}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(1234)
        config = tf.LlamaConfig(**common, **extra)
        config._attn_implementation = "eager"
        model = tf.LlamaForCausalLM(config).eval()
        with torch.no_grad():
            for pname, p in model.named_parameters():
                if pname.endswith("norm.weight"):
                    p.copy_(1.0 + 0.3 * torch.randn_like(p))
                else:
                    p.copy_(0.3 * torch.randn_like(p))
        model.save_pretrained(out, safe_serialization=True)
        path = os.path.join(out, "generation_config.json")
        if os.path.exists(path):
            os.remove(path)
        rot = model.model.rotary_emb

        def fresh():
            # dynamic scaling leaves the last stretched frequencies in place for the
            # next call; every reference starts from the model as loaded
            rot.register_buffer("inv_freq", rot.original_inv_freq.clone(), persistent=False)

        with torch.no_grad():
            fresh()
            logits = model(ids, use_cache=False).logits.float()
            fresh()
            batch_logits = model(batch, use_cache=False).logits.float()
            fresh()
            o = model(ids[:, :4], use_cache=True)
            rows, past = [o.logits[0]], o.past_key_values
            for i in range(4, ids.shape[1]):
                o = model(ids[:, i:i + 1], past_key_values=past, use_cache=True)
                rows.append(o.logits[0])
                past = o.past_key_values
            cached = torch.cat(rows).float()
        parity = {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "cached_logits": cached.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
        }
        save_file(parity, os.path.join(out, "parity.safetensors"))
        gap = (cached - logits[0]).abs().max().item()
        print(f"tiny_llama_rope_{name}: attention factor {rot.attention_scaling}, "
              f"one pass against token by token {gap:.2e}", sorted(os.listdir(out)))
        if name in ("linear", "yarn"):
            rope_gguf(name, model, config, rot.attention_scaling)


def rope_gguf(name, model, config, attention_factor):
    """The linear and yarn models as F32 GGUF files with the rope scaling keys
    convert_hf_to_gguf.py writes (GGUF has no mscale keys, so the attention
    factor transformers derives goes in yarn_attn_factor, as the converter
    writes an explicit attention_factor)."""
    import gguf
    import numpy as np

    gdir = os.path.join(HERE, "gguf")
    os.makedirs(gdir, exist_ok=True)
    gpath = os.path.join(gdir, f"tiny_llama_rope_{name}.gguf")
    p = config.rope_parameters
    w = gguf.GGUFWriter(gpath, "llama")
    w.add_name(f"tiny llama rope {name}")
    w.add_context_length(config.max_position_embeddings)
    w.add_embedding_length(config.hidden_size)
    w.add_block_count(config.num_hidden_layers)
    w.add_feed_forward_length(config.intermediate_size)
    w.add_head_count(config.num_attention_heads)
    w.add_head_count_kv(config.num_key_value_heads)
    w.add_layer_norm_rms_eps(config.rms_norm_eps)
    w.add_key_length(config.head_dim)
    w.add_value_length(config.head_dim)
    w.add_rope_freq_base(p["rope_theta"])
    w.add_rope_dimension_count(config.head_dim)
    w.add_vocab_size(config.vocab_size)
    if name == "linear":
        w.add_rope_scaling_type(gguf.RopeScalingType.LINEAR)
        w.add_rope_scaling_factor(p["factor"])
    else:
        w.add_rope_scaling_type(gguf.RopeScalingType.YARN)
        w.add_rope_scaling_factor(p["factor"])
        w.add_rope_scaling_orig_ctx_len(p["original_max_position_embeddings"])
        w.add_rope_scaling_yarn_attn_factor(float(attention_factor))
        w.add_rope_scaling_yarn_beta_fast(32.0)
        w.add_rope_scaling_yarn_beta_slow(1.0)
    sd = {k: v.detach().float().numpy() for k, v in model.state_dict().items()}
    tensors = [("token_embd.weight", sd["model.embed_tokens.weight"])]
    for i in range(config.num_hidden_layers):
        hp, b = f"model.layers.{i}.", f"blk.{i}."
        tensors += [
            (b + "attn_norm.weight", sd[hp + "input_layernorm.weight"]),
            (b + "attn_q.weight", gguf_permute(sd[hp + "self_attn.q_proj.weight"], config.num_attention_heads, None)),
            (b + "attn_k.weight", gguf_permute(sd[hp + "self_attn.k_proj.weight"], config.num_attention_heads, config.num_key_value_heads)),
            (b + "attn_v.weight", sd[hp + "self_attn.v_proj.weight"]),
            (b + "attn_output.weight", sd[hp + "self_attn.o_proj.weight"]),
            (b + "ffn_norm.weight", sd[hp + "post_attention_layernorm.weight"]),
            (b + "ffn_gate.weight", sd[hp + "mlp.gate_proj.weight"]),
            (b + "ffn_up.weight", sd[hp + "mlp.up_proj.weight"]),
            (b + "ffn_down.weight", sd[hp + "mlp.down_proj.weight"]),
        ]
    tensors += [("output_norm.weight", sd["model.norm.weight"]), ("output.weight", sd["lm_head.weight"])]
    for tname, arr in tensors:
        w.add_tensor(tname, np.ascontiguousarray(arr, dtype=np.float32))
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()
    print(f"gguf/tiny_llama_rope_{name}.gguf:", os.path.getsize(gpath), "bytes")


def gguf_lowbit(only=None):
    """A one-layer llama with 256-wide rows (the block of the K and i-quants)
    as Q2_K, IQ4_XS, Q4_K, Q5_K and Q6_K GGUF files (`only` picks some), every matrix of random well-formed blocks,
    and the logits transformers gives with the weights gguf-py dequantizes from
    them. gguf-py cannot quantize to these types, so the blocks are random."""
    import gguf
    import numpy as np
    import transformers as tf
    from gguf import GGMLQuantizationType as Q
    from gguf.constants import GGML_QUANT_SIZES
    from gguf.quants import dequantize

    out = os.path.join(HERE, "gguf")
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    cfg = tf.LlamaConfig(vocab_size=101, hidden_size=256, intermediate_size=256, num_hidden_layers=1,
                         num_attention_heads=4, num_key_value_heads=2, head_dim=64, max_position_embeddings=32,
                         rms_norm_eps=1e-6, rope_parameters={"rope_type": "default", "rope_theta": 10000.0},
                         tie_word_embeddings=False, bos_token_id=1, eos_token_id=2, pad_token_id=0)
    # (f16 offsets in a block, range of the scale): scales small enough that
    # the weights come out about the size of a trained model's
    kinds = {"q2_k": (Q.Q2_K, [80, 82], (0.002, 0.006)), "iq4_xs": (Q.IQ4_XS, [0], (2e-5, 6e-5)),
             "q4_k": (Q.Q4_K, [0, 2], (2e-5, 6e-5)), "q5_k": (Q.Q5_K, [0, 2], (1e-5, 3e-5)),
             "q6_k": (Q.Q6_K, [208], (5e-6, 1.5e-5))}
    seeds = {"q2_k": 311, "iq4_xs": 313, "q4_k": 317, "q5_k": 331, "q6_k": 337}

    def unpermute(w, n_head, n_head_kv):
        if n_head_kv is not None and n_head != n_head_kv:
            n_head = n_head_kv
        return w.reshape(n_head, w.shape[0] // n_head // 2, 2, *w.shape[1:]).swapaxes(1, 2).reshape(w.shape)

    for suffix, (qt, scale_at, (lo, hi)) in kinds.items():
        if only is not None and suffix not in only:
            continue
        rng = np.random.default_rng(seeds[suffix])
        values, size = GGML_QUANT_SIZES[qt]

        def random_matrix(rows, cols):
            blocks = rng.integers(0, 256, size=(rows * cols // values, size), dtype=np.uint8)
            for b in blocks:
                for at in scale_at:
                    d = np.float16(rng.uniform(lo, hi) * rng.choice([-1, 1]))
                    b[at:at + 2] = np.frombuffer(d.tobytes(), dtype=np.uint8)
            raw = blocks.reshape(rows, cols // values * size)
            return raw, dequantize(raw, qt).reshape(rows, cols).astype(np.float32)

        torch.manual_seed(5)
        model = tf.LlamaForCausalLM(cfg).eval().float()
        h, kv, nh = cfg.hidden_size, cfg.num_key_value_heads * cfg.head_dim, cfg.num_attention_heads
        shapes = [("token_embd.weight", "model.embed_tokens.weight", (cfg.vocab_size, h), None),
                  ("output.weight", "lm_head.weight", (cfg.vocab_size, h), None),
                  ("blk.0.attn_q.weight", "model.layers.0.self_attn.q_proj.weight", (h, h), "q"),
                  ("blk.0.attn_k.weight", "model.layers.0.self_attn.k_proj.weight", (kv, h), "k"),
                  ("blk.0.attn_v.weight", "model.layers.0.self_attn.v_proj.weight", (kv, h), None),
                  ("blk.0.attn_output.weight", "model.layers.0.self_attn.o_proj.weight", (h, h), None),
                  ("blk.0.ffn_gate.weight", "model.layers.0.mlp.gate_proj.weight", (cfg.intermediate_size, h), None),
                  ("blk.0.ffn_up.weight", "model.layers.0.mlp.up_proj.weight", (cfg.intermediate_size, h), None),
                  ("blk.0.ffn_down.weight", "model.layers.0.mlp.down_proj.weight", (h, cfg.intermediate_size), None)]
        params = dict(model.named_parameters())
        tensors = []
        with torch.no_grad():
            for gname, hname, (rows, cols), perm in shapes:
                raw, back = random_matrix(rows, cols)
                if perm is not None:
                    # the file holds Q and K in llama.cpp's row order
                    back = unpermute(back, nh, cfg.num_key_value_heads if perm == "k" else None)
                params[hname].copy_(torch.from_numpy(np.ascontiguousarray(back)))
                tensors.append((gname, raw, qt))
            for gname, hname in (("output_norm.weight", "model.norm.weight"),
                                 ("blk.0.attn_norm.weight", "model.layers.0.input_layernorm.weight"),
                                 ("blk.0.ffn_norm.weight", "model.layers.0.post_attention_layernorm.weight")):
                v = (1.0 + 0.1 * rng.standard_normal(h)).astype(np.float32)
                params[hname].copy_(torch.from_numpy(v))
                tensors.append((gname, v, None))
        path = os.path.join(out, f"tiny_llama_{suffix}.gguf")
        w = gguf.GGUFWriter(path, "llama")
        w.add_name(f"tiny llama {suffix}")
        w.add_context_length(cfg.max_position_embeddings)
        w.add_embedding_length(h)
        w.add_block_count(cfg.num_hidden_layers)
        w.add_feed_forward_length(cfg.intermediate_size)
        w.add_head_count(nh)
        w.add_head_count_kv(cfg.num_key_value_heads)
        w.add_layer_norm_rms_eps(cfg.rms_norm_eps)
        w.add_key_length(cfg.head_dim)
        w.add_value_length(cfg.head_dim)
        w.add_rope_freq_base(10000.0)
        w.add_rope_dimension_count(cfg.head_dim)
        w.add_vocab_size(cfg.vocab_size)
        w.add_tokenizer_model("llama")
        w.add_token_list([t[0] for t in spm_tokens])
        w.add_token_scores([float(t[1]) for t in spm_tokens])
        w.add_token_types([int(t[2]) for t in spm_tokens])
        w.add_bos_token_id(1)
        w.add_eos_token_id(2)
        w.add_add_bos_token(True)
        for gname, arr, raw in tensors:
            w.add_tensor(gname, np.ascontiguousarray(arr), raw_dtype=raw)
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        with torch.no_grad():
            parity = {
                "ids": ids.float().contiguous(),
                "logits": model(ids, use_cache=False).logits.float().contiguous(),
                "batch": batch.float().contiguous(),
                "batch_logits": model(batch, use_cache=False).logits.float().contiguous(),
            }
        save_file(parity, os.path.join(out, f"parity_llama_{suffix}.safetensors"))
        print(f"gguf/tiny_llama_{suffix}.gguf:", os.path.getsize(path), "bytes")


def tiny_gemma23():
    """Gemma 2 (soft caps, norms around both halves of a block, every second
    block with a sliding window) and Gemma 3 text (norms of the query and key
    heads, a slower rotation for the blocks with a window, a scaled one for the
    others) the size of the other tiny decoders, with more blocks so both kinds
    of block appear, as Hugging Face folders and F32 GGUF files written the way
    llama.cpp's converter writes them (1 added to every norm). A third folder
    holds the Gemma 3 weights as a model that also sees images, with a small
    made-up vision part, and the config written as older checkpoints have it."""
    import gguf
    import numpy as np
    import transformers as tf

    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    common = dict(
        vocab_size=101, hidden_size=32, num_attention_heads=4, num_key_value_heads=2,
        intermediate_size=48, max_position_embeddings=32, head_dim=8, rms_norm_eps=1e-6,
        bos_token_id=1, eos_token_id=2, pad_token_id=0, attention_dropout=0.0,
        sliding_window=4, query_pre_attn_scalar=8,
    )
    families = {
        "gemma2": (tf.Gemma2Config, tf.Gemma2ForCausalLM, dict(num_hidden_layers=4, attn_logit_softcapping=2.0, final_logit_softcapping=3.0)),
        "gemma3": (tf.Gemma3TextConfig, tf.Gemma3ForCausalLM, dict(num_hidden_layers=6, rope_parameters={
            "sliding_attention": {"rope_type": "default", "rope_theta": 10000.0},
            "full_attention": {"rope_type": "linear", "factor": 2.0, "rope_theta": 1000000.0}})),
    }
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    for fam, (cfg_cls, model_cls, extra) in families.items():
        out = os.path.join(HERE, f"tiny_{fam}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(1234)
        config = cfg_cls(**{**common, **extra})
        config._attn_implementation = "eager"
        model = model_cls(config).eval()
        with torch.no_grad():
            for name, p in model.named_parameters():
                p.copy_(0.3 * torch.randn_like(p))
        model.save_pretrained(out, safe_serialization=True)
        path = os.path.join(out, "generation_config.json")
        if os.path.exists(path):
            os.remove(path)
        with torch.no_grad():
            logits = model(ids, use_cache=False).logits.float()
            batch_logits = model(batch, use_cache=False).logits.float()
            seq = ids.clone()
            for _ in range(5):
                nxt = model(seq, use_cache=False).logits[0, -1].argmax()
                seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        parity = {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
            "greedy": seq.float().contiguous(),
        }
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_{fam}:", sorted(os.listdir(out)), config.layer_types, seq[0, ids.shape[1]:].tolist())

        # GGUF, as convert_hf_to_gguf.py writes Gemma 2 and 3
        sd = {k: v.detach().float().numpy() for k, v in model.state_dict().items()}
        gpath = os.path.join(HERE, "gguf", f"tiny_{fam}_f32.gguf")
        w = gguf.GGUFWriter(gpath, fam)
        w.add_name(f"tiny {fam}")
        w.add_context_length(config.max_position_embeddings)
        w.add_embedding_length(config.hidden_size)
        w.add_block_count(config.num_hidden_layers)
        w.add_feed_forward_length(config.intermediate_size)
        w.add_head_count(config.num_attention_heads)
        w.add_head_count_kv(config.num_key_value_heads)
        w.add_layer_norm_rms_eps(config.rms_norm_eps)
        w.add_key_length(config.head_dim)
        w.add_value_length(config.head_dim)
        w.add_sliding_window(config.sliding_window)
        if fam == "gemma2":
            w.add_rope_freq_base(config.rope_parameters["rope_theta"])
            w.add_float32(f"{fam}.attn_logit_softcapping", config.attn_logit_softcapping)
            w.add_float32(f"{fam}.final_logit_softcapping", config.final_logit_softcapping)
        else:
            w.add_rope_freq_base(1000000.0)
            w.add_rope_scaling_type(gguf.RopeScalingType.LINEAR)
            w.add_rope_scaling_factor(2.0)
        w.add_vocab_size(config.vocab_size)
        w.add_tokenizer_model("llama")
        w.add_token_list([t[0] for t in spm_tokens])
        w.add_token_scores([float(t[1]) for t in spm_tokens])
        w.add_token_types([int(t[2]) for t in spm_tokens])
        w.add_bos_token_id(1)
        w.add_eos_token_id(2)
        w.add_add_bos_token(True)
        norm = lambda a: a + 1.0  # noqa: E731
        tensors = [("token_embd.weight", sd["model.embed_tokens.weight"])]
        for i in range(config.num_hidden_layers):
            p, b = f"model.layers.{i}.", f"blk.{i}."
            tensors += [
                (b + "attn_norm.weight", norm(sd[p + "input_layernorm.weight"])),
                (b + "attn_q.weight", sd[p + "self_attn.q_proj.weight"]),
                (b + "attn_k.weight", sd[p + "self_attn.k_proj.weight"]),
                (b + "attn_v.weight", sd[p + "self_attn.v_proj.weight"]),
                (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
                (b + "post_attention_norm.weight", norm(sd[p + "post_attention_layernorm.weight"])),
                (b + "ffn_norm.weight", norm(sd[p + "pre_feedforward_layernorm.weight"])),
                (b + "ffn_gate.weight", sd[p + "mlp.gate_proj.weight"]),
                (b + "ffn_up.weight", sd[p + "mlp.up_proj.weight"]),
                (b + "ffn_down.weight", sd[p + "mlp.down_proj.weight"]),
                (b + "post_ffw_norm.weight", norm(sd[p + "post_feedforward_layernorm.weight"])),
            ]
            if fam == "gemma3":
                tensors += [(b + "attn_q_norm.weight", norm(sd[p + "self_attn.q_norm.weight"])),
                            (b + "attn_k_norm.weight", norm(sd[p + "self_attn.k_norm.weight"]))]
        tensors += [("output_norm.weight", norm(sd["model.norm.weight"]))]
        for name, arr in tensors:
            w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        print(f"gguf/tiny_{fam}_f32.gguf:", os.path.getsize(gpath), "bytes")


def tiny_deepseek(only=None):
    """DeepSeek V2 (queries projected directly, experts chosen from the best
    groups by a softmax) and V3 (queries through a smaller width, experts chosen
    by a sigmoid plus a bias), both with latent attention, a dense first block
    and a shared expert, as Hugging Face folders and F32 GGUF files written the
    way llama.cpp's converter writes them: V2's kv_b whole, V3's split per head
    into key and value parts as newer converters do."""
    import gguf
    import numpy as np
    import transformers as tf

    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    common = dict(
        vocab_size=101, hidden_size=32, num_hidden_layers=3, num_attention_heads=4, num_key_value_heads=4,
        intermediate_size=48, moe_intermediate_size=12, n_routed_experts=8, n_shared_experts=1,
        num_experts_per_tok=2, first_k_dense_replace=1, n_group=4, topk_group=2,
        kv_lora_rank=16, qk_nope_head_dim=8, qk_rope_head_dim=4, v_head_dim=8,
        max_position_embeddings=32, rms_norm_eps=1e-6, bos_token_id=1, eos_token_id=2, pad_token_id=0,
        attention_dropout=0.0, tie_word_embeddings=False,
    )
    families = {
        "deepseek_v2": (tf.DeepseekV2Config, tf.DeepseekV2ForCausalLM,
                        dict(q_lora_rank=None, topk_method="group_limited_greedy", routed_scaling_factor=1.5)),
        "deepseek_v3": (tf.DeepseekV3Config, tf.DeepseekV3ForCausalLM,
                        dict(q_lora_rank=24, norm_topk_prob=True, routed_scaling_factor=2.5)),
        # V3 stretched by YaRN past a trained 8 positions, mscale equal to mscale_all_dim as
        # in DeepSeek's own configs (GGUF keeps only the second)
        "deepseek_v3_yarn": (tf.DeepseekV3Config, tf.DeepseekV3ForCausalLM,
                             dict(q_lora_rank=24, norm_topk_prob=True, routed_scaling_factor=2.5,
                                  rope_scaling={"rope_type": "yarn", "factor": 4.0, "original_max_position_embeddings": 8,
                                                "mscale": 0.707, "mscale_all_dim": 0.707, "beta_fast": 32.0, "beta_slow": 1.0})),
    }
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    for fam, (cfg_cls, model_cls, extra) in families.items():
        if only is not None and fam not in only:
            continue
        v3 = fam.startswith("deepseek_v3")
        out = os.path.join(HERE, f"tiny_{fam}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(1234)
        config = cfg_cls(**{**common, **extra})
        config._attn_implementation = "eager"
        model = model_cls(config).eval()
        with torch.no_grad():
            for name, p in model.named_parameters():
                if name.endswith("norm.weight"):
                    p.copy_(1.0 + 0.3 * torch.randn_like(p))
                else:
                    p.copy_(0.3 * torch.randn_like(p))
            for name, b in model.named_buffers():
                if name.endswith("e_score_correction_bias"):
                    b.copy_(0.05 * torch.randn_like(b))
        model.save_pretrained(out, safe_serialization=True)
        path = os.path.join(out, "generation_config.json")
        if os.path.exists(path):
            os.remove(path)

        # how close each choice came to going the other way: the groups kept
        # against the best left out, and the experts chosen against the next
        gaps = []
        def record(m):
            orig = m.route_tokens_to_experts
            def wrapped(logits):
                x = logits.reshape(-1, config.n_routed_experts).float()
                if v3:
                    s = x.sigmoid() + m.gate.e_score_correction_bias
                    g = s.view(-1, config.n_group, config.n_routed_experts // config.n_group).topk(2, dim=-1)[0].sum(-1)
                else:
                    s = x.softmax(-1)
                    g = s.view(-1, config.n_group, config.n_routed_experts // config.n_group).max(-1).values
                gs = g.sort(-1, descending=True).values
                gaps.append((gs[:, config.topk_group - 1] - gs[:, config.topk_group]).min().item())
                keep = g.topk(config.topk_group, dim=-1)[1]
                mask = torch.zeros_like(g).scatter_(1, keep, 1).repeat_interleave(config.n_routed_experts // config.n_group, dim=1)
                c = s.masked_fill(mask == 0, float("-inf")).sort(-1, descending=True).values
                k = config.num_experts_per_tok
                gaps.append((c[:, k - 1] - c[:, k]).min().item())
                return orig(logits)
            m.route_tokens_to_experts = wrapped
        for layer in model.model.layers[config.first_k_dense_replace:]:
            # transformers 5.8 reads num_experts in group_limited_greedy but never sets it
            layer.mlp.num_experts = config.n_routed_experts
            record(layer.mlp)

        with torch.no_grad():
            logits = model(ids, use_cache=False).logits.float()
            batch_logits = model(batch, use_cache=False).logits.float()
            seq = ids.clone()
            for _ in range(5):
                nxt = model(seq, use_cache=False).logits[0, -1].argmax()
                seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        parity = {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
            "greedy": seq.float().contiguous(),
        }
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_{fam}:", sorted(os.listdir(out)), seq[0, ids.shape[1]:].tolist(), f"smallest router margin {min(gaps):.2e}")

        sd = {k: v.detach().float().numpy() for k, v in model.state_dict().items()}
        # a YaRN model twice: DeepSeek's mscale_all_dim as older converters write it
        # (times 0.1) and as newer ones do (as it is)
        scaling = config.rope_parameters if config.rope_parameters.get("rope_type") == "yarn" else None
        outputs = [(f"tiny_{fam}_f32.gguf", None)]
        if scaling is not None:
            m = scaling["mscale_all_dim"]
            outputs = [(f"tiny_{fam}_f32.gguf", 0.1 * m), (f"tiny_{fam}_new_f32.gguf", m)]
        for gname, log_mul in outputs:
            gpath = os.path.join(HERE, "gguf", gname)
            w = gguf.GGUFWriter(gpath, "deepseek2")
            a = "deepseek2."
            w.add_name(f"tiny {fam}")
            w.add_context_length(config.max_position_embeddings)
            w.add_embedding_length(config.hidden_size)
            w.add_block_count(config.num_hidden_layers)
            w.add_feed_forward_length(config.intermediate_size)
            w.add_head_count(config.num_attention_heads)
            w.add_head_count_kv(config.num_attention_heads)
            w.add_layer_norm_rms_eps(config.rms_norm_eps)
            w.add_rope_freq_base(10000.0)
            w.add_rope_dimension_count(config.qk_rope_head_dim)
            if log_mul is not None:
                w.add_rope_scaling_type(gguf.RopeScalingType.YARN)
                w.add_rope_scaling_factor(scaling["factor"])
                w.add_rope_scaling_orig_ctx_len(scaling["original_max_position_embeddings"])
                w.add_float32(a + "rope.scaling.yarn_log_multiplier", log_mul)
            qk = config.qk_nope_head_dim + config.qk_rope_head_dim
            if v3:
                # newer converters: the latent's sizes as the key/value lengths, the heads' as *_mla
                w.add_uint32(a + "attention.key_length", config.kv_lora_rank + config.qk_rope_head_dim)
                w.add_uint32(a + "attention.value_length", config.kv_lora_rank)
                w.add_uint32(a + "attention.key_length_mla", qk)
                w.add_uint32(a + "attention.value_length_mla", config.v_head_dim)
                w.add_uint32(a + "attention.q_lora_rank", config.q_lora_rank)
            else:
                w.add_uint32(a + "attention.key_length", qk)
                w.add_uint32(a + "attention.value_length", config.v_head_dim)
            w.add_uint32(a + "attention.kv_lora_rank", config.kv_lora_rank)
            w.add_uint32(a + "leading_dense_block_count", config.first_k_dense_replace)
            w.add_uint32(a + "expert_feed_forward_length", config.moe_intermediate_size)
            w.add_uint32(a + "expert_count", config.n_routed_experts)
            w.add_uint32(a + "expert_used_count", config.num_experts_per_tok)
            w.add_uint32(a + "expert_shared_count", config.n_shared_experts)
            w.add_float32(a + "expert_weights_scale", config.routed_scaling_factor)
            w.add_bool(a + "expert_weights_norm", bool(v3 and config.norm_topk_prob))
            w.add_uint32(a + "expert_gating_func", 2 if v3 else 1)
            w.add_uint32(a + "expert_group_count", config.n_group)
            w.add_uint32(a + "expert_group_used_count", config.topk_group)
            w.add_vocab_size(config.vocab_size)
            w.add_tokenizer_model("llama")
            w.add_token_list([t[0] for t in spm_tokens])
            w.add_token_scores([float(t[1]) for t in spm_tokens])
            w.add_token_types([int(t[2]) for t in spm_tokens])
            w.add_bos_token_id(1)
            w.add_eos_token_id(2)
            w.add_add_bos_token(True)
            tensors = [("token_embd.weight", sd["model.embed_tokens.weight"])]
            ef = config.moe_intermediate_size
            for i in range(config.num_hidden_layers):
                p, b = f"model.layers.{i}.", f"blk.{i}."
                tensors += [
                    (b + "attn_norm.weight", sd[p + "input_layernorm.weight"]),
                    (b + "attn_kv_a_mqa.weight", sd[p + "self_attn.kv_a_proj_with_mqa.weight"]),
                    (b + "attn_kv_a_norm.weight", sd[p + "self_attn.kv_a_layernorm.weight"]),
                    (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
                    (b + "ffn_norm.weight", sd[p + "post_attention_layernorm.weight"]),
                ]
                if v3:
                    tensors += [
                        (b + "attn_q_a.weight", sd[p + "self_attn.q_a_proj.weight"]),
                        (b + "attn_q_a_norm.weight", sd[p + "self_attn.q_a_layernorm.weight"]),
                        (b + "attn_q_b.weight", sd[p + "self_attn.q_b_proj.weight"]),
                    ]
                    kv_b = sd[p + "self_attn.kv_b_proj.weight"].reshape(config.num_attention_heads, config.qk_nope_head_dim + config.v_head_dim, -1)
                    tensors += [
                        (b + "attn_k_b.weight", kv_b[:, :config.qk_nope_head_dim, :].transpose(0, 2, 1)),
                        (b + "attn_v_b.weight", kv_b[:, config.qk_nope_head_dim:, :]),
                    ]
                else:
                    tensors += [
                        (b + "attn_q.weight", sd[p + "self_attn.q_proj.weight"]),
                        (b + "attn_kv_b.weight", sd[p + "self_attn.kv_b_proj.weight"]),
                    ]
                if i < config.first_k_dense_replace:
                    tensors += [
                        (b + "ffn_gate.weight", sd[p + "mlp.gate_proj.weight"]),
                        (b + "ffn_up.weight", sd[p + "mlp.up_proj.weight"]),
                        (b + "ffn_down.weight", sd[p + "mlp.down_proj.weight"]),
                    ]
                    continue
                gate_up = sd[p + "mlp.experts.gate_up_proj"]
                tensors += [
                    (b + "ffn_gate_inp.weight", sd[p + "mlp.gate.weight"]),
                    (b + "ffn_gate_exps.weight", gate_up[:, :ef]),
                    (b + "ffn_up_exps.weight", gate_up[:, ef:]),
                    (b + "ffn_down_exps.weight", sd[p + "mlp.experts.down_proj"]),
                    (b + "ffn_gate_shexp.weight", sd[p + "mlp.shared_experts.gate_proj.weight"]),
                    (b + "ffn_up_shexp.weight", sd[p + "mlp.shared_experts.up_proj.weight"]),
                    (b + "ffn_down_shexp.weight", sd[p + "mlp.shared_experts.down_proj.weight"]),
                ]
                if v3:
                    tensors += [(b + "exp_probs_b.bias", sd[p + "mlp.gate.e_score_correction_bias"])]
            tensors += [("output_norm.weight", sd["model.norm.weight"]), ("output.weight", sd["lm_head.weight"])]
            for name, arr in tensors:
                w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
            w.write_header_to_file()
            w.write_kv_data_to_file()
            w.write_tensors_to_file()
            w.close()
            print(f"gguf/{gname}:", os.path.getsize(gpath), "bytes")

def real_yarn():
    """A real model with YaRN, for the ignored test that checks it: the GGUF
    file named by QBNEX_REAL_GGUF (a Qwen3, say) loaded by transformers, saved
    as a folder in QBNEX_REAL_OUT with YaRN added to its config (factor 4 past
    a trained 32 positions, so the stretching is in use within the 96 ids), and
    transformers' logits for those ids in parity.safetensors there. Nothing of
    it is committed: the folder holds the whole model."""
    import transformers as tf

    src, out = os.environ["QBNEX_REAL_GGUF"], os.environ["QBNEX_REAL_OUT"]
    model = tf.AutoModelForCausalLM.from_pretrained(os.path.dirname(src), gguf_file=os.path.basename(src), dtype=torch.float32)
    model.save_pretrained(out, safe_serialization=True)
    path = os.path.join(out, "config.json")
    with open(path, encoding="utf-8") as f:
        cfg = json.load(f)
    theta = (cfg.get("rope_parameters") or {}).get("rope_theta", cfg.get("rope_theta", 10000.0))
    cfg["rope_parameters"] = {"rope_type": "yarn", "factor": 4.0, "original_max_position_embeddings": 32, "rope_theta": theta}
    cfg.pop("rope_scaling", None)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(cfg, f, indent=2)
    g = torch.Generator().manual_seed(77)
    ids = torch.randint(3, cfg["vocab_size"] - 1, (1, 96), generator=g)
    with torch.no_grad():
        plain = model(ids, use_cache=False).logits.float()
        del model
        yarn = tf.AutoModelForCausalLM.from_pretrained(out, dtype=torch.float32).eval()
        logits = yarn(ids, use_cache=False).logits.float()
    save_file({"ids": ids.float().contiguous(), "logits": logits.contiguous()}, os.path.join(out, "parity.safetensors"))
    print(f"{out}: attention factor {yarn.model.rotary_emb.attention_scaling}, "
          f"YaRN against none {(logits - plain).abs().max().item():.3f}")


def lora_reference(only=None):
    """LoRA adapters on tiny models, written as PEFT writes them
    (adapter_model.safetensors with base_model.model.model.layers.{i}...lora_A/B
    names and adapter_config.json), and what transformers gives with them: the
    adapter added to each projection's output by a hook, scale·(x·Aᵀ)·Bᵀ, as
    PEFT's LoRA layer computes it (PEFT itself is not needed). o_proj has a
    rank and alpha of its own (rank_pattern, alpha_pattern). parity.safetensors
    holds the token ids, the scores, and the gradients of the summed
    cross-entropy of the tokens after the first five (the answer) with respect
    to every A and B (named grad.<tensor name>). Phi-3 has its adapters on its
    joined qkv_proj and gate_up_proj, as PEFT puts them there. DeepSeek V2 and
    V3 have theirs on the latent attention's q_a_proj, q_b_proj (or q_proj),
    kv_a_proj_with_mqa, kv_b_proj and o_proj."""
    from transformers import AutoModelForCausalLM

    ids = torch.tensor([[1, 17, 42, 9, 63, 5, 88, 23, 2]], dtype=torch.long)
    answer_from = 5
    rank, alpha, o_rank, o_alpha = 4, 8.0, 2, 6.0
    families = {
        "llama": ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"],
        "gemma2": ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"],
        "phi3": ["qkv_proj", "o_proj", "gate_up_proj", "down_proj"],
        "mixtral": ["q_proj", "k_proj", "v_proj", "o_proj"],
        # latent attention: V2 projects queries directly, V3 through a smaller width
        "deepseek_v2": ["q_proj", "kv_a_proj_with_mqa", "kv_b_proj", "o_proj"],
        "deepseek_v3": ["q_a_proj", "q_b_proj", "kv_a_proj_with_mqa", "kv_b_proj", "o_proj"],
        # Falcon's fused query_key_value, its output projection "dense" and its MLP
        "falcon_new": ["query_key_value", "dense", "dense_h_to_4h", "dense_4h_to_h"],
        # falcon-rw: ALiBi and a bias on every projection
        "falcon_rw": ["query_key_value", "dense", "dense_h_to_4h", "dense_4h_to_h"],
    }
    for fam, targets in (families.items() if only is None else [(f, families[f]) for f in only]):
        # transformers 5.8's eager Falcon adds ALiBi twice; SDPA adds it once
        impl = "sdpa" if fam == "falcon_rw" else "eager"
        model = AutoModelForCausalLM.from_pretrained(os.path.join(HERE, f"tiny_{fam}"), attn_implementation=impl).eval()
        falcon = fam.startswith("falcon")
        blocks, parts, prefix = ((model.transformer.h, ("self_attention", "mlp"), "transformer.h") if falcon
                                 else (model.model.layers, ("self_attn", "mlp"), "model.layers"))
        own = "dense" if falcon else "o_proj"
        for layer in blocks:
            if hasattr(layer.mlp, "experts") and hasattr(model.config, "n_routed_experts"):
                # transformers 5.8 reads num_experts in group_limited_greedy but never sets it
                layer.mlp.num_experts = model.config.n_routed_experts
        for p in model.parameters():
            p.requires_grad_(False)
        torch.manual_seed(77)
        tensors, hooks = {}, []
        for i, layer in enumerate(blocks):
            for part in parts:
                block = getattr(layer, part)
                for name in targets:
                    lin = getattr(block, name, None)
                    if not isinstance(lin, torch.nn.Linear):
                        continue
                    r, a = (o_rank, o_alpha) if name == own else (rank, alpha)
                    A = (0.3 * torch.randn(r, lin.in_features)).requires_grad_(True)
                    B = (0.3 * torch.randn(lin.out_features, r)).requires_grad_(True)
                    key = f"base_model.model.{prefix}.{i}.{part}.{name}"
                    tensors[f"{key}.lora_A.weight"] = A
                    tensors[f"{key}.lora_B.weight"] = B
                    s = a / r
                    hooks.append(lin.register_forward_hook(lambda m, inp, out, A=A, B=B, s=s: out + s * (inp[0] @ A.T) @ B.T))
        logits = model(ids).logits[0]
        loss = torch.nn.functional.cross_entropy(logits[answer_from - 1:-1], ids[0, answer_from:], reduction="sum")
        loss.backward()
        for h in hooks:
            h.remove()
        out = os.path.join(HERE, f"tiny_lora_{fam}")
        os.makedirs(out, exist_ok=True)
        save_file({k: v.detach().contiguous() for k, v in tensors.items()}, os.path.join(out, "adapter_model.safetensors"))
        config = {
            "peft_type": "LORA", "task_type": "CAUSAL_LM", "r": rank, "lora_alpha": alpha,
            "rank_pattern": {own: o_rank}, "alpha_pattern": {own: o_alpha},
            "target_modules": targets, "lora_dropout": 0.0, "bias": "none", "use_rslora": False,
            "base_model_name_or_path": f"tiny_{fam}",
        }
        with open(os.path.join(out, "adapter_config.json"), "w", encoding="utf-8") as f:
            json.dump(config, f, indent=2)
        parity = {"ids": ids.float(), "logits": logits.detach().contiguous(), "loss": loss.detach().reshape(1)}
        parity.update({f"grad.{k}": v.grad.contiguous() for k, v in tensors.items()})
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_lora_{fam}: {len(tensors) // 2} adapters, loss {loss.item():.4f}")


def lora_experts():
    """Adapters on a mixture of experts made by PEFT itself (target_parameters
    on the experts' joined gate_up_proj and their down_proj, which PEFT keeps
    as one A [r·experts, inputs] and one B [outputs, r·experts] whose columns
    take the experts in turn; target_modules on the attention, and on
    DeepSeek's dense blocks and shared experts). parity.safetensors is as
    lora_reference's, the gradients named after the saved tensors."""
    from peft import LoraConfig, get_peft_model
    from transformers import AutoModelForCausalLM

    ids = torch.tensor([[1, 17, 42, 9, 63, 5, 88, 23, 2]], dtype=torch.long)
    answer_from = 5
    families = {
        "mixtral": ["q_proj", "o_proj"],
        "deepseek_v2": ["o_proj", "gate_proj", "up_proj", "down_proj"],
        "deepseek_v3": ["o_proj", "gate_proj", "up_proj", "down_proj"],
    }
    for fam, modules in families.items():
        model = AutoModelForCausalLM.from_pretrained(os.path.join(HERE, f"tiny_{fam}"), attn_implementation="eager").eval()
        for layer in model.model.layers:
            if hasattr(layer.mlp, "experts") and hasattr(model.config, "n_routed_experts"):
                # transformers 5.8 reads num_experts in group_limited_greedy but never sets it
                layer.mlp.num_experts = model.config.n_routed_experts
        cfg = LoraConfig(r=4, lora_alpha=8, target_modules=modules, target_parameters=["mlp.experts.gate_up_proj", "mlp.experts.down_proj"])
        model = get_peft_model(model, cfg).eval()
        torch.manual_seed(78)
        lora = {n: p for n, p in model.named_parameters() if "lora_" in n}
        with torch.no_grad():
            for p in lora.values():
                p.copy_(0.3 * torch.randn_like(p))
        logits = model(input_ids=ids).logits[0]
        loss = torch.nn.functional.cross_entropy(logits[answer_from - 1:-1], ids[0, answer_from:], reduction="sum")
        loss.backward()
        out = os.path.join(HERE, f"tiny_lora_{fam}_experts")
        model.save_pretrained(out)
        # the model card PEFT writes says nothing the tests need
        os.remove(os.path.join(out, "README.md"))
        parity = {"ids": ids.float(), "logits": logits.detach().contiguous(), "loss": loss.detach().reshape(1)}
        parity.update({f"grad.{n.replace('.default', '')}": p.grad.contiguous() for n, p in lora.items()})
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_lora_{fam}_experts: {len(lora) // 2} adapters, loss {loss.item():.4f}")


def tiny_falcon():
    """Random Falcons of the three shapes transformers' FalconModel has, with the
    same parity file as tiny_decoders, and the two llama.cpp reads as F32 GGUF:

    - tiny_falcon: Falcon 7B's (attention and MLP side by side from one LayerNorm,
      one key/value head);
    - tiny_falcon_new: Falcon 40B/180B's new_decoder_architecture (a LayerNorm for
      each side, two key/value heads, queries, keys and values grouped by key head);
    - tiny_falcon_seq: attention then MLP, each after its own LayerNorm, a key and
      value head per query head (falcon-rw's shape, without its ALiBi);
    - tiny_falcon_rw: that shape with falcon-rw's ALiBi and biases on every
      projection, over six heads (the slopes past the largest power of two).

    The GGUF files hold query_key_value as convert_hf_to_gguf.py's FalconModel
    writes it (queries, then keys, then values) and ln_mlp as attn_norm, ln_attn
    as attn_norm_2."""
    import gguf
    import numpy as np
    import transformers as tf

    common = dict(vocab_size=101, hidden_size=32, num_hidden_layers=2, num_attention_heads=4, ffn_hidden_size=48,
                  max_position_embeddings=32, layer_norm_epsilon=1e-5, bos_token_id=1, eos_token_id=2,
                  hidden_dropout=0.0, attention_dropout=0.0)
    shapes = {
        "falcon": dict(multi_query=True, parallel_attn=True, new_decoder_architecture=False),
        "falcon_new": dict(new_decoder_architecture=True, num_kv_heads=2, parallel_attn=True),
        "falcon_seq": dict(multi_query=False, parallel_attn=False, new_decoder_architecture=False),
        "falcon_rw": dict(multi_query=False, parallel_attn=False, new_decoder_architecture=False, alibi=True, bias=True,
                          hidden_size=48, num_attention_heads=6),
    }
    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    for fam, extra in shapes.items():
        out = os.path.join(HERE, f"tiny_{fam}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(4321)
        config = tf.FalconConfig(**{**common, **extra})
        # transformers' eager path adds ALiBi twice (alone and again in the mask); SDPA adds it once
        config._attn_implementation = "sdpa" if config.alibi else "eager"
        model = tf.FalconForCausalLM(config).eval()
        with torch.no_grad():
            for name, p in model.named_parameters():
                if name.endswith(("layernorm.weight", "ln_attn.weight", "ln_mlp.weight", "ln_f.weight")):
                    p.copy_(1.0 + 0.3 * torch.randn_like(p))
                else:
                    p.copy_(0.3 * torch.randn_like(p))
        model.save_pretrained(out, safe_serialization=True)
        path = os.path.join(out, "generation_config.json")
        if os.path.exists(path):
            os.remove(path)
        with torch.no_grad():
            logits = model(ids, use_cache=False).logits.float()
            batch_logits = model(batch, use_cache=False).logits.float()
            seq = ids.clone()
            for _ in range(5):
                nxt = model(seq, use_cache=False).logits[0, -1].argmax()
                seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        parity = {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
            "greedy": seq.float().contiguous(),
        }
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_{fam}:", sorted(os.listdir(out)), seq[0, ids.shape[1]:].tolist())
        if fam in ("falcon_seq", "falcon_rw"):
            continue  # llama.cpp's Falcon is always side by side, and has no ALiBi

        heads, hd = config.num_attention_heads, config.hidden_size // config.num_attention_heads
        kv = config.num_kv_heads if config.new_decoder_architecture else 1
        gpath = os.path.join(HERE, "gguf", f"tiny_{fam}_f32.gguf")
        w = gguf.GGUFWriter(gpath, "falcon")
        w.add_name(f"tiny {fam}")
        w.add_context_length(config.max_position_embeddings)
        w.add_tensor_data_layout("jploski")
        w.add_embedding_length(config.hidden_size)
        w.add_feed_forward_length(config.ffn_hidden_size)
        w.add_block_count(config.num_hidden_layers)
        w.add_head_count(heads)
        w.add_head_count_kv(kv)
        w.add_layer_norm_eps(config.layer_norm_epsilon)
        w.add_vocab_size(config.vocab_size)
        names = {
            "transformer.word_embeddings.weight": "token_embd.weight",
            "transformer.ln_f.weight": "output_norm.weight",
            "transformer.ln_f.bias": "output_norm.bias",
        }
        layer_names = {
            "input_layernorm": "attn_norm", "ln_mlp": "attn_norm", "ln_attn": "attn_norm_2",
            "self_attention.query_key_value": "attn_qkv", "self_attention.dense": "attn_output",
            "mlp.dense_h_to_4h": "ffn_up", "mlp.dense_4h_to_h": "ffn_down",
        }
        for name, p in model.named_parameters():
            if name == "lm_head.weight":
                continue
            a = p.detach().numpy().astype(np.float32)
            if name in names:
                gname = names[name]
            else:
                i, rest = name[len("transformer.h."):].split(".", 1)
                base, kind = rest.rsplit(".", 1)
                gname = f"blk.{i}.{layer_names[base]}.{kind}"
                if base == "self_attention.query_key_value":
                    qkv = a.reshape(kv, heads // kv + 2, hd, a.shape[1])
                    a = np.concatenate([qkv[:, :-2].reshape(heads * hd, -1), qkv[:, -2].reshape(kv * hd, -1),
                                        qkv[:, -1].reshape(kv * hd, -1)])
            w.add_tensor(gname, np.ascontiguousarray(a))
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        save_file({k: parity[k] for k in ("ids", "logits", "batch", "batch_logits")},
                  os.path.join(HERE, "gguf", f"parity_{fam}_f32.safetensors"))
        print(f"  {os.path.basename(gpath)}")


def tiny_mamba():
    """Random Mambas of transformers' three state-space families, with the same
    parity file as tiny_decoders, and each as llama.cpp's converter writes it to
    an F32 GGUF file (A stored as -exp(A_log), the convolution squeezed to
    [channels, kernel], Mamba 2's A and D as one column, its norm one row a group):

    - tiny_mamba: Mamba 1;
    - tiny_falcon_mamba: Mamba 1 with B, C and the step sizes' input RMS-normed
      (mixer_rms_eps equal to the blocks' epsilon, which llama.cpp uses for both);
    - tiny_mamba2: Mamba 2 with two groups and an untied output layer. The
      reference Mamba 2 (mamba_ssm, and llama.cpp) norms each group's channels
      in its gated RMSNorm; transformers' Mamba2 norms them all together, so its
      norm is made per group here first."""
    import gguf
    import numpy as np
    import torch.nn.functional as F
    import transformers as tf
    import transformers.models.mamba2.modeling_mamba2 as m2

    def grouped(self, hidden_states, gate=None):
        dtype = hidden_states.dtype
        h = hidden_states.to(torch.float32)
        if gate is not None:
            h = h * F.silu(gate.to(torch.float32))
        *lead, n = h.shape
        g = getattr(self, "groups", 1)
        h = h.view(*lead, g, n // g)
        h = h * torch.rsqrt(h.pow(2).mean(-1, keepdim=True) + self.variance_epsilon)
        return self.weight * h.view(*lead, n).to(dtype)

    m2.MambaRMSNormGated.forward = grouped
    common = dict(vocab_size=101, hidden_size=32, num_hidden_layers=2, layer_norm_epsilon=1e-5, conv_kernel=4, expand=2,
                  bos_token_id=1, eos_token_id=2, pad_token_id=0)
    shapes = {
        "mamba": (tf.MambaConfig, tf.MambaForCausalLM, dict(state_size=8, time_step_rank=4)),
        "falcon_mamba": (tf.FalconMambaConfig, tf.FalconMambaForCausalLM,
                         dict(state_size=8, time_step_rank=4, mixer_rms_eps=1e-5)),
        "mamba2": (tf.Mamba2Config, tf.Mamba2ForCausalLM,
                   dict(state_size=16, num_heads=8, head_dim=8, n_groups=2, chunk_size=4, tie_word_embeddings=False)),
    }
    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    for fam, (Config, Model, extra) in shapes.items():
        out = os.path.join(HERE, f"tiny_{fam}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(4321)
        config = Config(**{**common, **extra})
        model = Model(config).eval()
        with torch.no_grad():
            for name, p in model.named_parameters():
                if name.endswith(("A_log", "dt_bias", "dt_proj.bias", ".D")):
                    p.add_(0.1 * torch.randn_like(p))  # near the init, which keeps the scan stable
                elif name.endswith("norm.weight") or name.endswith("norm_f.weight"):
                    p.copy_(1.0 + 0.3 * torch.randn_like(p))
                else:
                    p.copy_(0.3 * torch.randn_like(p))
        for mod in model.modules():
            if isinstance(mod, m2.MambaRMSNormGated):
                mod.groups = config.n_groups
        model.save_pretrained(out, safe_serialization=True)
        path = os.path.join(out, "generation_config.json")
        if os.path.exists(path):
            os.remove(path)
        with torch.no_grad():
            logits = model(ids, use_cache=False).logits.float()
            batch_logits = model(batch, use_cache=False).logits.float()
            seq = ids.clone()
            for _ in range(5):
                nxt = model(seq, use_cache=False).logits[0, -1].argmax()
                seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        parity = {
            "ids": ids.float().contiguous(),
            "logits": logits.contiguous(),
            "batch": batch.float().contiguous(),
            "batch_logits": batch_logits.contiguous(),
            "greedy": seq.float().contiguous(),
        }
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_{fam}:", sorted(os.listdir(out)), seq[0, ids.shape[1]:].tolist())

        v2 = fam == "mamba2"
        arch = "mamba2" if v2 else "mamba"
        gpath = os.path.join(HERE, "gguf", f"tiny_{fam}_f32.gguf")
        w = gguf.GGUFWriter(gpath, arch)
        w.add_name(f"tiny {fam}")
        w.add_context_length(2 ** 20)
        w.add_embedding_length(config.hidden_size)
        w.add_block_count(config.num_hidden_layers)
        w.add_ssm_conv_kernel(config.conv_kernel)
        inner = config.expand * config.hidden_size
        w.add_ssm_inner_size(inner)
        w.add_ssm_state_size(config.state_size)
        w.add_ssm_time_step_rank(config.num_heads if v2 else config.time_step_rank)
        if v2:
            w.add_ssm_group_count(config.n_groups)
        w.add_layer_norm_rms_eps(config.layer_norm_epsilon)
        if fam == "falcon_mamba":
            w.add_ssm_dt_b_c_rms(True)
        w.add_vocab_size(config.vocab_size)
        names = {"backbone.embeddings.weight": "token_embd.weight", "backbone.norm_f.weight": "output_norm.weight",
                 "lm_head.weight": "output.weight"}
        layer_names = {"norm.weight": "attn_norm.weight", "mixer.in_proj.weight": "ssm_in.weight",
                       "mixer.conv1d.weight": "ssm_conv1d.weight", "mixer.conv1d.bias": "ssm_conv1d.bias",
                       "mixer.x_proj.weight": "ssm_x.weight", "mixer.dt_proj.weight": "ssm_dt.weight",
                       "mixer.dt_proj.bias": "ssm_dt.bias", "mixer.dt_bias": "ssm_dt.bias", "mixer.A_log": "ssm_a",
                       "mixer.D": "ssm_d", "mixer.norm.weight": "ssm_norm.weight", "mixer.out_proj.weight": "ssm_out.weight"}
        for name, p in model.named_parameters():
            if name == "lm_head.weight" and config.tie_word_embeddings:
                continue
            a = p.detach().float()
            if name in names:
                gname = names[name]
            else:
                i, rest = name[len("backbone.layers."):].split(".", 1)
                gname = f"blk.{i}.{layer_names[rest]}"
                if rest == "mixer.A_log":
                    a = -torch.exp(a)
                if rest == "mixer.conv1d.weight":
                    a = a.squeeze(1)
                elif v2 and rest in ("mixer.A_log", "mixer.D"):
                    a = a.reshape(-1, 1)
                elif v2 and rest == "mixer.norm.weight":
                    a = a.reshape(config.n_groups, inner // config.n_groups)
            w.add_tensor(gname, np.ascontiguousarray(a.numpy().astype(np.float32)))
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        print(f"  {os.path.basename(gpath)}")


def tiny_t5():
    """Random T5s (encoder-decoder) with a parity file of an input, the decoder's
    input after decoder_start_token_id, its logits and five greedy tokens:

    - tiny_t5: the original T5 (ReLU feed-forward, the output layer tied to the
      embedding and its input scaled by d_model^-0.5);
    - tiny_flan_t5: T5 v1.1 / Flan-T5 (gated GELU with tanh, heads of a d_kv that is
      not d_model / heads, an output layer of its own, nothing scaled).

    transformers 5 ties lm_head to the embedding even when the config says not to
    (it only stops the scaling), while v1.1 checkpoints keep a separate lm_head;
    here the v1.1 model gets one of its own before anything is computed, and the
    files are written from its weights directly."""
    import json
    import transformers as tf

    common = dict(vocab_size=101, d_model=32, num_layers=2, num_decoder_layers=3, relative_attention_num_buckets=8,
                  relative_attention_max_distance=20, layer_norm_epsilon=1e-6, dropout_rate=0.0,
                  decoder_start_token_id=0, eos_token_id=1, pad_token_id=0)
    shapes = {
        "t5": dict(num_heads=4, d_kv=8, d_ff=48, feed_forward_proj="relu", tie_word_embeddings=True),
        "flan_t5": dict(num_heads=4, d_kv=6, d_ff=40, feed_forward_proj="gated-gelu", tie_word_embeddings=False),
    }
    enc = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31, 1]], dtype=torch.long)
    dec = torch.tensor([[0, 12, 54, 3, 77, 9]], dtype=torch.long)
    for fam, extra in shapes.items():
        out = os.path.join(HERE, f"tiny_{fam}")
        os.makedirs(out, exist_ok=True)
        torch.manual_seed(4321)
        config = tf.T5Config(**{**common, **extra})
        model = tf.T5ForConditionalGeneration(config).eval()
        with torch.no_grad():
            if not extra["tie_word_embeddings"]:
                model.lm_head.weight = torch.nn.Parameter(torch.empty_like(model.shared.weight))
            for name, p in model.named_parameters():
                if name.endswith("layer_norm.weight"):
                    p.copy_(1.0 + 0.3 * torch.randn_like(p))
                elif name.endswith("relative_attention_bias.weight"):
                    p.copy_(torch.randn_like(p))
                else:
                    p.copy_(0.3 * torch.randn_like(p))
        state = {k: v.detach().clone().contiguous() for k, v in model.state_dict().items()
                 if not k.endswith("embed_tokens.weight") and (k != "lm_head.weight" or not extra["tie_word_embeddings"])}
        save_file(state, os.path.join(out, "model.safetensors"))
        cfg = config.to_dict()
        cfg["tie_word_embeddings"] = extra["tie_word_embeddings"]
        cfg.pop("scale_decoder_outputs", None)
        cfg.pop("transformers_version", None)
        with open(os.path.join(out, "config.json"), "w") as f:
            json.dump(cfg, f, indent=2)
        with torch.no_grad():
            logits = model(input_ids=enc, decoder_input_ids=dec, use_cache=False).logits.float()
            seq = torch.tensor([[config.decoder_start_token_id]])
            for _ in range(5):
                nxt = model(input_ids=enc, decoder_input_ids=seq, use_cache=False).logits[0, -1].argmax()
                seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
        parity = {"enc": enc.float().contiguous(), "dec": dec.float().contiguous(), "logits": logits.contiguous(),
                  "greedy": seq.float().contiguous()}
        save_file(parity, os.path.join(out, "parity.safetensors"))
        print(f"tiny_{fam}:", sorted(os.listdir(out)), seq[0, 1:].tolist())

def tiny_rwkv():
    """A random RWKV-4 (transformers' RwkvForCausalLM, on its CPU path) with the
    same parity file as tiny_decoders: an attention width (24) that is not the
    stream's (32), a feed-forward of 56, and rescale_every 2, so the third
    block's output weights are halved and the stream halved after the second
    block, as transformers does at inference; in float32 that changes nothing
    but rounding, which the test checks. Saved before the first forward pass,
    which is when transformers halves the weights in place."""
    import transformers as tf

    out = os.path.join(HERE, "tiny_rwkv")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(4321)
    config = tf.RwkvConfig(vocab_size=101, context_length=64, hidden_size=32, num_hidden_layers=3, attention_hidden_size=24,
                           intermediate_size=56, layer_norm_epsilon=1e-5, rescale_every=2, bos_token_id=0, eos_token_id=0,
                           tie_word_embeddings=False)
    model = tf.RwkvForCausalLM(config).eval()
    with torch.no_grad():
        for name, p in model.named_parameters():
            if "time_mix" in name:
                p.copy_(torch.rand_like(p))
            elif name.endswith(("time_decay", "time_first")):
                p.copy_(torch.randn_like(p))
            elif "ln" in name and name.endswith(".weight"):
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            elif "ln" in name and name.endswith(".bias"):
                p.copy_(0.1 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    path = os.path.join(out, "generation_config.json")
    if os.path.exists(path):
        os.remove(path)
    ids = torch.tensor([[5, 17, 3, 99, 42, 0, 7, 64, 23, 11, 88, 31]], dtype=torch.long)
    batch = torch.tensor([[1, 2, 3, 4, 5, 6, 7], [60, 50, 40, 30, 20, 10, 100]], dtype=torch.long)
    with torch.no_grad():
        logits = model(ids, use_cache=False).logits.float()
        batch_logits = model(batch, use_cache=False).logits.float()
        seq = ids.clone()
        for _ in range(5):
            nxt = model(seq, use_cache=False).logits[0, -1].argmax()
            seq = torch.cat([seq, nxt.view(1, 1)], dim=1)
    assert model.rwkv.layers_are_rescaled
    parity = {"ids": ids.float().contiguous(), "logits": logits.contiguous(), "batch": batch.float().contiguous(),
              "batch_logits": batch_logits.contiguous(), "greedy": seq.float().contiguous()}
    save_file(parity, os.path.join(out, "parity.safetensors"))
    print("tiny_rwkv:", sorted(os.listdir(out)), seq[0, ids.shape[1]:].tolist())


def tiny_gemma3_vision():
    """A random Gemma 3 that sees images (transformers' Gemma3ForConditionalGeneration):
    a SigLIP tower of two blocks over 16x16 pictures in 4x4 patches (16 of
    them), pooled 2x2 into 4 tokens a picture, the projector, and the
    language part of tiny_gemma3. The prompt holds two pictures, so the test
    sees their tokens attend to each other both ways, the second picture not
    to the first's, and the window of 4 widened over a picture. The parity
    file keeps the pictures (pixel_values), the ids, the tower's projected
    tokens and the scores."""
    import transformers as tf

    out = os.path.join(HERE, "tiny_gemma3_vision")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(5150)
    text = tf.Gemma3TextConfig(vocab_size=101, hidden_size=32, intermediate_size=48, num_hidden_layers=6,
                               num_attention_heads=4, num_key_value_heads=2, head_dim=8, max_position_embeddings=64,
                               rms_norm_eps=1e-6, query_pre_attn_scalar=8, sliding_window=4,
                               hidden_activation="gelu_pytorch_tanh",
                               layer_types=["sliding_attention"] * 5 + ["full_attention"],
                               rope_parameters={"full_attention": {"rope_type": "linear", "factor": 2.0, "rope_theta": 1000000.0},
                                                "sliding_attention": {"rope_type": "default", "rope_theta": 10000.0}})
    vision = tf.SiglipVisionConfig(hidden_size=16, intermediate_size=24, num_hidden_layers=2, num_attention_heads=2,
                                   image_size=16, patch_size=4, num_channels=3, layer_norm_eps=1e-6,
                                   hidden_act="gelu_pytorch_tanh", vision_use_head=False)
    config = tf.Gemma3Config(text_config=text.to_dict(), vision_config=vision.to_dict(), mm_tokens_per_image=4,
                             boi_token_index=98, eoi_token_index=99, image_token_index=100)
    config.text_config.bos_token_id, config.text_config.eos_token_id, config.text_config.pad_token_id = 2, 1, 0
    model = tf.Gemma3ForConditionalGeneration(config).eval()
    with torch.no_grad():
        for name, p in model.named_parameters():
            if "norm" in name and name.endswith(".weight") and "vision_tower" in name:
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            elif "norm" in name and name.endswith(".bias"):
                p.copy_(0.1 * torch.randn_like(p))
            elif "norm" in name:
                p.copy_(0.3 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    # as Google's checkpoints name them: the tower under "vision_model."
    from safetensors.torch import load
    path = os.path.join(out, "model.safetensors")
    with open(path, "rb") as f:
        sd = load(f.read())
    save_file({k.replace("vision_tower.", "vision_tower.vision_model.", 1): v.contiguous() for k, v in sd.items()}, path)
        # the text keys as Google's checkpoints write them (rope_local_base_freq,
    # sliding_window_pattern), which the loader must read as the newer ones
    cpath = os.path.join(out, "config.json")
    with open(cpath, encoding="utf-8") as f:
        cfg = json.load(f)
    tc = cfg["text_config"]
    for k in ("layer_types", "rope_parameters"):
        tc.pop(k, None)
    tc.update({"rope_theta": 1000000.0, "rope_local_base_freq": 10000.0,
               "rope_scaling": {"rope_type": "linear", "factor": 2.0}, "sliding_window_pattern": 6})
    with open(cpath, "w", encoding="utf-8") as f:
        json.dump(cfg, f, indent=2)
    for extra in ("generation_config.json",):
        path = os.path.join(out, extra)
        if os.path.exists(path):
            os.remove(path)
    pixels = torch.rand(2, 3, 16, 16) * 2.0 - 1.0
    I = 100
    ids = torch.tensor([[2, 5, 98, I, I, I, I, 99, 7, 98, I, I, I, I, 99, 11, 13]], dtype=torch.long)
    types = (ids == I).long()
    with torch.no_grad():
        feats = model.get_image_features(pixels)
        feats = getattr(feats, "pooler_output", feats)
        logits = model(input_ids=ids, pixel_values=pixels, token_type_ids=types, use_cache=False).logits.float()
        text_ids = torch.tensor([[2, 5, 7, 11, 13, 17]], dtype=torch.long)
        text_logits = model(input_ids=text_ids, use_cache=False).logits.float()
    parity = {"pixels": pixels.contiguous(), "ids": ids.float().contiguous(), "image_tokens": feats.float().reshape(-1, 32).contiguous(),
              "logits": logits.contiguous(), "text_ids": text_ids.float().contiguous(), "text_logits": text_logits.contiguous()}
    save_file(parity, os.path.join(out, "parity.safetensors"))
    print("tiny_gemma3_vision:", sorted(os.listdir(out)), tuple(feats.shape) if hasattr(feats, "shape") else type(feats))


def gemma3_vision_gguf():
    """tiny_gemma3_vision as llama.cpp keeps a Gemma 3 that sees pictures: the
    language part as a "gemma3" GGUF whose tokens 98, 99 and 100 are
    <start_of_image>, <end_of_image> and <image_soft_token>, and the picture
    part as a separate "clip" file (mmproj) with the gemma3 projector, named
    by the gguf package's own map, the soft norm's weight plus 1 as the
    converter writes it, and the pooling's square (2 here, 4 by default)."""
    import gguf
    import numpy as np
    from safetensors.numpy import load_file

    d = os.path.join(HERE, "tiny_gemma3_vision")
    cfg = json.load(open(os.path.join(d, "config.json")))
    tc, vc = cfg["text_config"], cfg["vision_config"]
    sd = load_file(os.path.join(d, "model.safetensors"))
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    for i, t in ((98, "<start_of_image>"), (99, "<end_of_image>"), (100, "<image_soft_token>")):
        spm_tokens[i] = [t, 0.0, 3]
    norm = lambda a: a + 1.0  # noqa: E731
    gpath = os.path.join(HERE, "gguf", "tiny_gemma3_vision_f32.gguf")
    w = gguf.GGUFWriter(gpath, "gemma3")
    w.add_name("tiny gemma3 vision")
    w.add_context_length(tc["max_position_embeddings"])
    w.add_embedding_length(tc["hidden_size"])
    w.add_block_count(tc["num_hidden_layers"])
    w.add_feed_forward_length(tc["intermediate_size"])
    w.add_head_count(tc["num_attention_heads"])
    w.add_head_count_kv(tc["num_key_value_heads"])
    w.add_layer_norm_rms_eps(tc["rms_norm_eps"])
    w.add_key_length(tc["head_dim"])
    w.add_value_length(tc["head_dim"])
    w.add_sliding_window(tc["sliding_window"])
    w.add_rope_freq_base(1000000.0)
    w.add_rope_scaling_type(gguf.RopeScalingType.LINEAR)
    w.add_rope_scaling_factor(2.0)
    w.add_vocab_size(tc["vocab_size"])
    w.add_tokenizer_model("llama")
    w.add_token_list([t[0] for t in spm_tokens])
    w.add_token_scores([float(t[1]) for t in spm_tokens])
    w.add_token_types([int(t[2]) for t in spm_tokens])
    w.add_bos_token_id(2)
    w.add_eos_token_id(1)
    w.add_add_bos_token(True)
    tensors = [("token_embd.weight", sd["language_model.model.embed_tokens.weight"])]
    for i in range(tc["num_hidden_layers"]):
        p, b = f"language_model.model.layers.{i}.", f"blk.{i}."
        tensors += [
            (b + "attn_norm.weight", norm(sd[p + "input_layernorm.weight"])),
            (b + "attn_q.weight", sd[p + "self_attn.q_proj.weight"]),
            (b + "attn_k.weight", sd[p + "self_attn.k_proj.weight"]),
            (b + "attn_v.weight", sd[p + "self_attn.v_proj.weight"]),
            (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
            (b + "post_attention_norm.weight", norm(sd[p + "post_attention_layernorm.weight"])),
            (b + "ffn_norm.weight", norm(sd[p + "pre_feedforward_layernorm.weight"])),
            (b + "ffn_gate.weight", sd[p + "mlp.gate_proj.weight"]),
            (b + "ffn_up.weight", sd[p + "mlp.up_proj.weight"]),
            (b + "ffn_down.weight", sd[p + "mlp.down_proj.weight"]),
            (b + "post_ffw_norm.weight", norm(sd[p + "post_feedforward_layernorm.weight"])),
            (b + "attn_q_norm.weight", norm(sd[p + "self_attn.q_norm.weight"])),
            (b + "attn_k_norm.weight", norm(sd[p + "self_attn.k_norm.weight"])),
        ]
    tensors += [("output_norm.weight", norm(sd["language_model.model.norm.weight"]))]
    for name, arr in tensors:
        w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()

    mpath = os.path.join(HERE, "gguf", "tiny_gemma3_mmproj_f32.gguf")
    m = gguf.GGUFWriter(mpath, "clip")
    K = gguf.Keys.ClipVision
    m.add_bool(gguf.Keys.Clip.HAS_VISION_ENCODER, True)
    m.add_string(gguf.Keys.Clip.PROJECTOR_TYPE, gguf.VisionProjectorType.GEMMA3)
    m.add_uint32(K.IMAGE_SIZE, vc["image_size"])
    m.add_uint32(K.PATCH_SIZE, vc["patch_size"])
    m.add_uint32(K.EMBEDDING_LENGTH, vc["hidden_size"])
    m.add_uint32(K.FEED_FORWARD_LENGTH, vc["intermediate_size"])
    m.add_uint32(K.BLOCK_COUNT, vc["num_hidden_layers"])
    m.add_uint32(K.Attention.HEAD_COUNT, vc["num_attention_heads"])
    m.add_float32(K.Attention.LAYERNORM_EPS, vc["layer_norm_eps"])
    m.add_array(K.IMAGE_MEAN, [0.5, 0.5, 0.5])
    m.add_array(K.IMAGE_STD, [0.5, 0.5, 0.5])
    m.add_bool(K.USE_GELU, True)
    side, per = vc["image_size"] // vc["patch_size"], int(cfg["mm_tokens_per_image"] ** 0.5)
    m.add_uint32(K.Projector.SCALE_FACTOR, side // per)
    names = gguf.get_tensor_name_map(gguf.MODEL_ARCH.MMPROJ, vc["num_hidden_layers"])
    for k, arr in sd.items():
        if not k.startswith(("vision_tower.", "multi_modal_projector.")):
            continue
        k = k.replace("mm_input_projection_weight", "mm_input_projection.weight")
        name = names.get_name(k, try_suffixes=(".weight", ".bias"))
        assert name is not None, k
        if "soft_emb_norm" in name:
            arr = arr + 1.0
        m.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    m.write_header_to_file()
    m.write_kv_data_to_file()
    m.write_tensors_to_file()
    m.close()
    print("gguf/tiny_gemma3_vision_f32.gguf:", os.path.getsize(gpath), "bytes; gguf/tiny_gemma3_mmproj_f32.gguf:", os.path.getsize(mpath), "bytes")


def tiny_llava():
    """A random LLaVA 1.5 (transformers' LlavaForConditionalGeneration): a CLIP
    tower of three blocks over 16x16 pictures in 4x4 patches with its class
    token and the norm before the blocks, read after the second block
    (vision_feature_layer -2) without the class token, the two-layer GELU
    projector, and a small Llama. The prompt holds two pictures of 16 tokens;
    their tokens attend causally, as LLaVA's do. Saved with the names of the
    llava-hf checkpoints."""
    import transformers as tf
    from safetensors.torch import load

    out = os.path.join(HERE, "tiny_llava")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(1515)
    text = tf.LlamaConfig(vocab_size=101, hidden_size=32, intermediate_size=48, num_hidden_layers=2,
                          num_attention_heads=4, num_key_value_heads=2, max_position_embeddings=64,
                          rms_norm_eps=1e-5, bos_token_id=1, eos_token_id=2, tie_word_embeddings=False)
    vision = tf.CLIPVisionConfig(hidden_size=16, intermediate_size=24, num_hidden_layers=3, num_attention_heads=2,
                                 image_size=16, patch_size=4, num_channels=3, layer_norm_eps=1e-5,
                                 hidden_act="quick_gelu", projection_dim=16)
    config = tf.LlavaConfig(text_config=text.to_dict(), vision_config=vision.to_dict(), image_token_index=100,
                            projector_hidden_act="gelu", vision_feature_layer=-2,
                            vision_feature_select_strategy="default", image_seq_length=16)
    model = tf.LlavaForConditionalGeneration(config).eval()
    with torch.no_grad():
        for name, p in model.named_parameters():
            if ("norm" in name or "layrnorm" in name) and name.endswith(".weight") and p.dim() == 1:
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            elif ("norm" in name or "layrnorm" in name) and name.endswith(".bias"):
                p.copy_(0.1 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    path = os.path.join(out, "model.safetensors")
    with open(path, "rb") as f:
        sd = load(f.read())
    # llava-hf's names: the language model's own "model." and lm_head under language_model
    def hf(k):
        k = k.removeprefix("model.")
        if k.startswith("vision_tower.") and not k.startswith("vision_tower.vision_model."):
            k = "vision_tower.vision_model." + k[len("vision_tower."):]
        if k.startswith("language_model.") and not k.startswith(("language_model.model.", "language_model.lm_head.")):
            k = "language_model.model." + k[len("language_model."):]
        return "language_model." + k if k.startswith("lm_head.") else k
    save_file({hf(k): v.contiguous() for k, v in sd.items()}, path)
    gen = os.path.join(out, "generation_config.json")
    if os.path.exists(gen):
        os.remove(gen)
    pixels = torch.rand(2, 3, 16, 16) * 2.0 - 1.0
    I = 100
    ids = torch.tensor([[1, 5, 7] + [I] * 16 + [9, 11] + [I] * 16 + [13, 17, 19]], dtype=torch.long)
    with torch.no_grad():
        feats = model.get_image_features(pixel_values=pixels, vision_feature_layer=-2, vision_feature_select_strategy="default")
        feats = getattr(feats, "pooler_output", feats)
        feats = torch.stack(list(feats)) if isinstance(feats, (list, tuple)) else feats
        logits = model(input_ids=ids, pixel_values=pixels, use_cache=False).logits.float()
    parity = {"pixels": pixels.contiguous(), "ids": ids.float().contiguous(),
              "image_tokens": feats.float().reshape(-1, 32).contiguous(), "logits": logits.contiguous()}
    save_file(parity, os.path.join(out, "parity.safetensors"))
    print("tiny_llava:", sorted(os.listdir(out)), tuple(feats.shape), sorted(k for k in load_file_keys(path))[:3])


def llava_gguf():
    """tiny_llava as llama.cpp keeps a LLaVA 1.5: the language part as a
    "llama" GGUF (q and k permuted, no <image> token in its vocabulary) and
    the picture part as a "clip" file with the mlp projector (mm.0 and mm.2),
    the class token, the norm before the blocks and only the blocks that run:
    llama.cpp's LLaVA files leave out the block after the one read."""
    import gguf
    import numpy as np
    from safetensors.numpy import load_file

    d = os.path.join(HERE, "tiny_llava")
    cfg = json.load(open(os.path.join(d, "config.json")))
    tc, vc = cfg["text_config"], cfg["vision_config"]
    sd = load_file(os.path.join(d, "model.safetensors"))
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    gpath = os.path.join(HERE, "gguf", "tiny_llava_f32.gguf")
    w = gguf.GGUFWriter(gpath, "llama")
    w.add_name("tiny llava")
    w.add_context_length(tc["max_position_embeddings"])
    w.add_embedding_length(tc["hidden_size"])
    w.add_block_count(tc["num_hidden_layers"])
    w.add_feed_forward_length(tc["intermediate_size"])
    w.add_head_count(tc["num_attention_heads"])
    w.add_head_count_kv(tc["num_key_value_heads"])
    w.add_layer_norm_rms_eps(tc["rms_norm_eps"])
    w.add_rope_freq_base(tc.get("rope_theta", 10000.0))
    w.add_rope_dimension_count(tc["hidden_size"] // tc["num_attention_heads"])
    w.add_vocab_size(tc["vocab_size"])
    w.add_tokenizer_model("llama")
    w.add_token_list([t[0] for t in spm_tokens])
    w.add_token_scores([float(t[1]) for t in spm_tokens])
    w.add_token_types([int(t[2]) for t in spm_tokens])
    w.add_bos_token_id(1)
    w.add_eos_token_id(2)
    w.add_add_bos_token(True)
    nh, kv = tc["num_attention_heads"], tc["num_key_value_heads"]
    tensors = [("token_embd.weight", sd["language_model.model.embed_tokens.weight"])]
    for i in range(tc["num_hidden_layers"]):
        p, b = f"language_model.model.layers.{i}.", f"blk.{i}."
        tensors += [
            (b + "attn_norm.weight", sd[p + "input_layernorm.weight"]),
            (b + "attn_q.weight", gguf_permute(sd[p + "self_attn.q_proj.weight"], nh, None)),
            (b + "attn_k.weight", gguf_permute(sd[p + "self_attn.k_proj.weight"], nh, kv)),
            (b + "attn_v.weight", sd[p + "self_attn.v_proj.weight"]),
            (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
            (b + "ffn_norm.weight", sd[p + "post_attention_layernorm.weight"]),
            (b + "ffn_gate.weight", sd[p + "mlp.gate_proj.weight"]),
            (b + "ffn_up.weight", sd[p + "mlp.up_proj.weight"]),
            (b + "ffn_down.weight", sd[p + "mlp.down_proj.weight"]),
        ]
    tensors += [("output_norm.weight", sd["language_model.model.norm.weight"]), ("output.weight", sd["language_model.lm_head.weight"])]
    for name, arr in tensors:
        w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()

    run = vc["num_hidden_layers"] + 1 + cfg["vision_feature_layer"]
    mpath = os.path.join(HERE, "gguf", "tiny_llava_mmproj_f32.gguf")
    m = gguf.GGUFWriter(mpath, "clip")
    K = gguf.Keys.ClipVision
    m.add_bool(gguf.Keys.Clip.HAS_VISION_ENCODER, True)
    m.add_string(gguf.Keys.Clip.PROJECTOR_TYPE, "mlp")  # the name clip.cpp reads; gguf-py has no constant for it
    m.add_uint32(K.IMAGE_SIZE, vc["image_size"])
    m.add_uint32(K.PATCH_SIZE, vc["patch_size"])
    m.add_uint32(K.EMBEDDING_LENGTH, vc["hidden_size"])
    m.add_uint32(K.FEED_FORWARD_LENGTH, vc["intermediate_size"])
    m.add_uint32(K.BLOCK_COUNT, run)
    m.add_uint32(K.Attention.HEAD_COUNT, vc["num_attention_heads"])
    m.add_float32(K.Attention.LAYERNORM_EPS, vc["layer_norm_eps"])
    m.add_array(K.IMAGE_MEAN, [0.48145466, 0.4578275, 0.40821073])
    m.add_array(K.IMAGE_STD, [0.26862954, 0.26130258, 0.27577711])
    names = gguf.get_tensor_name_map(gguf.MODEL_ARCH.MMPROJ, vc["num_hidden_layers"])
    for k, arr in sd.items():
        if k.startswith("multi_modal_projector."):
            name = k.replace("multi_modal_projector.linear_1", "mm.0").replace("multi_modal_projector.linear_2", "mm.2")
        elif k.startswith("vision_tower."):
            if ".layers." in k and int(k.split(".layers.")[1].split(".")[0]) >= run:
                continue
            if "post_layernorm" in k:
                continue
            name = names.get_name(k, try_suffixes=(".weight", ".bias"))
            if name is None and k.endswith("class_embedding"):
                name = "v.class_embd"
            assert name is not None, k
        else:
            continue
        m.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    m.write_header_to_file()
    m.write_kv_data_to_file()
    m.write_tensors_to_file()
    m.close()
    print("gguf/tiny_llava_f32.gguf:", os.path.getsize(gpath), "bytes; gguf/tiny_llava_mmproj_f32.gguf:", os.path.getsize(mpath), "bytes")


def tiny_qwen2_vl():
    """A random Qwen2-VL (transformers' Qwen2VLForConditionalGeneration): a
    vision tower of two blocks over 4x4 patches of two copies in time, merged
    2x2 into tokens of a small Qwen2 whose rotation comes in three parts
    (mrope_section [2, 1, 1] of a head's 4 pairs). Two pictures of different
    shapes (32x32 and 16x32 pixels, so 4x4 and 2x4 tokens) go through the
    image processor, whose patches are kept with the pictures. Saved with
    the names of Qwen's own checkpoints (model.layers, visual, lm_head)."""
    import numpy as np
    import transformers as tf
    from safetensors.torch import load

    out = os.path.join(HERE, "tiny_qwen2_vl")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(2727)
    text = dict(vocab_size=101, hidden_size=32, intermediate_size=48, num_hidden_layers=2, num_attention_heads=4,
                num_key_value_heads=2, max_position_embeddings=128, rms_norm_eps=1e-6, bos_token_id=1, eos_token_id=2,
                rope_parameters={"rope_type": "default", "rope_theta": 10000.0, "mrope_section": [2, 1, 1]})
    vision = dict(depth=2, embed_dim=16, hidden_size=32, num_heads=2, mlp_ratio=2, patch_size=4,
                  spatial_merge_size=2, temporal_patch_size=2, in_channels=3, hidden_act="quick_gelu")
    config = tf.Qwen2VLConfig(text_config=text, vision_config=vision, image_token_id=100, video_token_id=97,
                              vision_start_token_id=98, vision_end_token_id=99, tie_word_embeddings=False)
    config._attn_implementation = "eager"
    model = tf.Qwen2VLForConditionalGeneration(config).eval()
    with torch.no_grad():
        for name, p in model.named_parameters():
            if ("norm" in name or "ln_q" in name) and name.endswith(".weight") and p.dim() == 1:
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            elif ("norm" in name or "ln_q" in name) and name.endswith(".bias"):
                p.copy_(0.1 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    path = os.path.join(out, "model.safetensors")
    with open(path, "rb") as f:
        sd = load(f.read())

    def qwen(k):
        # transformers 5 may write either; Qwen's checkpoints say model.layers and visual
        if k.startswith("model.language_model."):
            return "model." + k[len("model.language_model."):]
        if k.startswith("model.visual."):
            return k[len("model."):]
        return k
    save_file({qwen(k): v.contiguous() for k, v in sd.items()}, path)
    gen = os.path.join(out, "generation_config.json")
    if os.path.exists(gen):
        os.remove(gen)
    proc = tf.Qwen2VLImageProcessor(min_pixels=8 * 8, max_pixels=64 * 64, patch_size=4, temporal_patch_size=2, merge_size=2)
    proc.save_pretrained(out)
    rng = np.random.default_rng(5)
    images = [rng.integers(0, 256, (32, 32, 3), dtype=np.uint8), rng.integers(0, 256, (16, 32, 3), dtype=np.uint8)]
    got = proc(images=images, return_tensors="pt")
    pixels, grid = got["pixel_values"].float(), got["image_grid_thw"]
    assert grid.tolist() == [[1, 8, 8], [1, 4, 8]], grid.tolist()
    I, S, E = 100, 98, 99
    ids = [1, 5, 7, S] + [I] * 16 + [E, 9, 11, S] + [I] * 8 + [E, 13, 17, 19]
    ids = torch.tensor([ids], dtype=torch.long)
    types = (ids == I).int()
    with torch.no_grad():
        feats = model.model.get_image_features(pixel_values=pixels, image_grid_thw=grid)
        feats = getattr(feats, "pooler_output", feats)
        feats = torch.cat(list(feats)) if isinstance(feats, (list, tuple)) else feats
        logits = model(input_ids=ids, pixel_values=pixels, image_grid_thw=grid, mm_token_type_ids=types, use_cache=False).logits.float()
        greedy = model.generate(input_ids=ids, pixel_values=pixels, image_grid_thw=grid, mm_token_type_ids=types,
                                attention_mask=torch.ones_like(ids), max_new_tokens=5, do_sample=False)
        text_ids = torch.tensor([[1, 5, 7, 9, 11, 13]], dtype=torch.long)
        text_logits = model(input_ids=text_ids, use_cache=False).logits.float()
    parity = {"images": torch.tensor(np.concatenate([images[0].reshape(-1), images[1].reshape(-1)]), dtype=torch.float32) / 255.0,
              "pixels": pixels.contiguous(), "grid": grid.float().contiguous(), "ids": ids.float().contiguous(),
              "image_tokens": feats.float().contiguous(), "logits": logits.contiguous(), "greedy": greedy.float().contiguous(),
              "text_ids": text_ids.float().contiguous(), "text_logits": text_logits.contiguous()}
    save_file(parity, os.path.join(out, "parity.safetensors"))
    print("tiny_qwen2_vl:", sorted(os.listdir(out)), tuple(pixels.shape), tuple(feats.shape), greedy[0, ids.shape[1]:].tolist())


def qwen2_vl_gguf():
    """tiny_qwen2_vl as llama.cpp keeps a Qwen2-VL: the language part as a
    "qwen2vl" GGUF (rope.dimension_sections [2, 1, 1, 0]; tokens 98, 99 and 100
    are <|vision_start|>, <|vision_end|> and <|image_pad|>) and the picture
    part as a "clip" file with the qwen2vl_merger projector, as its converter
    writes it: the patch embedding split per copy in time, qkv split, the
    language model's width as feed_forward_length, and no merge size."""
    import gguf
    import numpy as np
    from safetensors.numpy import load_file

    d = os.path.join(HERE, "tiny_qwen2_vl")
    cfg = json.load(open(os.path.join(d, "config.json")))
    tc, vc = cfg["text_config"], cfg["vision_config"]
    sd = load_file(os.path.join(d, "model.safetensors"))
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    for i, t in ((98, "<|vision_start|>"), (99, "<|vision_end|>"), (100, "<|image_pad|>")):
        spm_tokens[i] = [t, 0.0, 3]
    gpath = os.path.join(HERE, "gguf", "tiny_qwen2_vl_f32.gguf")
    w = gguf.GGUFWriter(gpath, "qwen2vl")
    w.add_name("tiny qwen2 vl")
    w.add_context_length(tc["max_position_embeddings"])
    w.add_embedding_length(tc["hidden_size"])
    w.add_block_count(tc["num_hidden_layers"])
    w.add_feed_forward_length(tc["intermediate_size"])
    w.add_head_count(tc["num_attention_heads"])
    w.add_head_count_kv(tc["num_key_value_heads"])
    w.add_layer_norm_rms_eps(tc["rms_norm_eps"])
    w.add_rope_freq_base(tc["rope_parameters"]["rope_theta"])
    w.add_rope_dimension_sections(tc["rope_parameters"]["mrope_section"] + [0])
    w.add_vocab_size(tc["vocab_size"])
    w.add_tokenizer_model("llama")
    w.add_token_list([t[0] for t in spm_tokens])
    w.add_token_scores([float(t[1]) for t in spm_tokens])
    w.add_token_types([int(t[2]) for t in spm_tokens])
    w.add_bos_token_id(1)
    w.add_eos_token_id(2)
    w.add_add_bos_token(True)
    tensors = [("token_embd.weight", sd["model.embed_tokens.weight"])]
    for i in range(tc["num_hidden_layers"]):
        p, b = f"model.layers.{i}.", f"blk.{i}."
        tensors += [
            (b + "attn_norm.weight", sd[p + "input_layernorm.weight"]),
            (b + "attn_q.weight", sd[p + "self_attn.q_proj.weight"]),
            (b + "attn_q.bias", sd[p + "self_attn.q_proj.bias"]),
            (b + "attn_k.weight", sd[p + "self_attn.k_proj.weight"]),
            (b + "attn_k.bias", sd[p + "self_attn.k_proj.bias"]),
            (b + "attn_v.weight", sd[p + "self_attn.v_proj.weight"]),
            (b + "attn_v.bias", sd[p + "self_attn.v_proj.bias"]),
            (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
            (b + "ffn_norm.weight", sd[p + "post_attention_layernorm.weight"]),
            (b + "ffn_gate.weight", sd[p + "mlp.gate_proj.weight"]),
            (b + "ffn_up.weight", sd[p + "mlp.up_proj.weight"]),
            (b + "ffn_down.weight", sd[p + "mlp.down_proj.weight"]),
        ]
    tensors += [("output_norm.weight", sd["model.norm.weight"]), ("output.weight", sd["lm_head.weight"])]
    for name, arr in tensors:
        w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()

    mpath = os.path.join(HERE, "gguf", "tiny_qwen2_vl_mmproj_f32.gguf")
    m = gguf.GGUFWriter(mpath, "clip")
    K = gguf.Keys.ClipVision
    m.add_bool(gguf.Keys.Clip.HAS_VISION_ENCODER, True)
    m.add_string(gguf.Keys.Clip.PROJECTOR_TYPE, gguf.VisionProjectorType.QWEN2VL)
    m.add_uint32(K.IMAGE_SIZE, 560)
    m.add_uint32(K.PATCH_SIZE, vc["patch_size"])
    m.add_uint32(K.EMBEDDING_LENGTH, vc["embed_dim"])
    m.add_uint32(K.FEED_FORWARD_LENGTH, vc["hidden_size"])  # as the converter writes it
    m.add_uint32(K.BLOCK_COUNT, vc["depth"])
    m.add_uint32(K.Attention.HEAD_COUNT, vc["num_heads"])
    m.add_float32(K.Attention.LAYERNORM_EPS, 1e-6)
    m.add_uint32(K.IMAGE_MIN_PIXELS, 64)
    m.add_uint32(K.IMAGE_MAX_PIXELS, 4096)
    m.add_array(K.IMAGE_MEAN, [0.48145466, 0.4578275, 0.40821073])
    m.add_array(K.IMAGE_STD, [0.26862954, 0.26130258, 0.27577711])
    e = vc["embed_dim"]
    vis = []
    pe = sd["visual.patch_embed.proj.weight"]
    vis += [("v.patch_embd.weight", pe[:, :, 0]), ("v.patch_embd.weight.1", pe[:, :, 1])]
    for i in range(vc["depth"]):
        p, b = f"visual.blocks.{i}.", f"v.blk.{i}."
        qkv_w, qkv_b = sd[p + "attn.qkv.weight"], sd[p + "attn.qkv.bias"]
        for j, x in enumerate(("attn_q", "attn_k", "attn_v")):
            vis += [(b + x + ".weight", qkv_w[j * e:(j + 1) * e]), (b + x + ".bias", qkv_b[j * e:(j + 1) * e])]
        for hf, g in (("attn.proj", "attn_out"), ("norm1", "ln1"), ("norm2", "ln2"), ("mlp.fc1", "ffn_up"), ("mlp.fc2", "ffn_down")):
            vis += [(b + g + ".weight", sd[p + hf + ".weight"]), (b + g + ".bias", sd[p + hf + ".bias"])]
    for hf, g in (("visual.merger.ln_q", "v.post_ln"), ("visual.merger.mlp.0", "mm.0"), ("visual.merger.mlp.2", "mm.2")):
        vis += [(g + ".weight", sd[hf + ".weight"]), (g + ".bias", sd[hf + ".bias"])]
    for name, arr in vis:
        m.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    m.write_header_to_file()
    m.write_kv_data_to_file()
    m.write_tensors_to_file()
    m.close()
    print("gguf/tiny_qwen2_vl_f32.gguf:", os.path.getsize(gpath), "bytes; gguf/tiny_qwen2_vl_mmproj_f32.gguf:", os.path.getsize(mpath), "bytes")


def tiny_qwen2_5_vl():
    """A random Qwen2.5-VL (transformers' Qwen2_5_VLForConditionalGeneration):
    a vision tower of three blocks with RMSNorms and a gated SiLU feed-forward
    part, its attention kept within windows of 16 pixels (2x2 tokens) except in
    block 1, over 4x4 patches of two copies in time merged 2x2 into tokens of
    the same small Qwen2 as tiny_qwen2_vl. Two pictures, 32x32 and 24x40 pixels
    (4x4 and 3x5 tokens, so the second's windows come out ragged), go through
    the image processor, whose patches are kept with the pictures."""
    import numpy as np
    import transformers as tf
    from safetensors.torch import load

    out = os.path.join(HERE, "tiny_qwen2_5_vl")
    os.makedirs(out, exist_ok=True)
    torch.manual_seed(2525)
    text = dict(vocab_size=101, hidden_size=32, intermediate_size=48, num_hidden_layers=2, num_attention_heads=4,
                num_key_value_heads=2, max_position_embeddings=128, rms_norm_eps=1e-6, bos_token_id=1, eos_token_id=2,
                rope_parameters={"rope_type": "default", "rope_theta": 10000.0, "mrope_section": [2, 1, 1]})
    vision = dict(depth=3, hidden_size=16, intermediate_size=24, num_heads=2, out_hidden_size=32, patch_size=4,
                  spatial_merge_size=2, temporal_patch_size=2, in_channels=3, hidden_act="silu", window_size=16,
                  fullatt_block_indexes=[1])
    config = tf.Qwen2_5_VLConfig(text_config=text, vision_config=vision, image_token_id=100, video_token_id=97,
                                 vision_start_token_id=98, vision_end_token_id=99, tie_word_embeddings=False)
    config._attn_implementation = "eager"
    model = tf.Qwen2_5_VLForConditionalGeneration(config).eval()
    with torch.no_grad():
        for name, p in model.named_parameters():
            if ("norm" in name or "ln_q" in name) and name.endswith(".weight") and p.dim() == 1:
                p.copy_(1.0 + 0.3 * torch.randn_like(p))
            else:
                p.copy_(0.3 * torch.randn_like(p))
    model.save_pretrained(out, safe_serialization=True)
    path = os.path.join(out, "model.safetensors")
    with open(path, "rb") as f:
        sd = load(f.read())

    def qwen(k):
        if k.startswith("model.language_model."):
            return "model." + k[len("model.language_model."):]
        if k.startswith("model.visual."):
            return k[len("model."):]
        return k
    save_file({qwen(k): v.contiguous() for k, v in sd.items()}, path)
    gen = os.path.join(out, "generation_config.json")
    if os.path.exists(gen):
        os.remove(gen)
    proc = tf.Qwen2VLImageProcessor(min_pixels=8 * 8, max_pixels=64 * 64, patch_size=4, temporal_patch_size=2, merge_size=2)
    proc.save_pretrained(out)
    rng = np.random.default_rng(6)
    images = [rng.integers(0, 256, (32, 32, 3), dtype=np.uint8), rng.integers(0, 256, (24, 40, 3), dtype=np.uint8)]
    got = proc(images=images, return_tensors="pt")
    pixels, grid = got["pixel_values"].float(), got["image_grid_thw"]
    assert grid.tolist() == [[1, 8, 8], [1, 6, 10]], grid.tolist()
    I, S, E = 100, 98, 99
    ids = [1, 5, 7, S] + [I] * 16 + [E, 9, 11, S] + [I] * 15 + [E, 13, 17, 19]
    ids = torch.tensor([ids], dtype=torch.long)
    types = (ids == I).int()
    with torch.no_grad():
        feats = model.model.get_image_features(pixel_values=pixels, image_grid_thw=grid)
        feats = getattr(feats, "pooler_output", feats)
        feats = torch.cat(list(feats)) if isinstance(feats, (list, tuple)) else feats
        logits = model(input_ids=ids, pixel_values=pixels, image_grid_thw=grid, mm_token_type_ids=types, use_cache=False).logits.float()
        greedy = model.generate(input_ids=ids, pixel_values=pixels, image_grid_thw=grid, mm_token_type_ids=types,
                                attention_mask=torch.ones_like(ids), max_new_tokens=5, do_sample=False)
    parity = {"images": torch.tensor(np.concatenate([images[0].reshape(-1), images[1].reshape(-1)]), dtype=torch.float32) / 255.0,
              "pixels": pixels.contiguous(), "ids": ids.float().contiguous(), "image_tokens": feats.float().contiguous(),
              "logits": logits.contiguous(), "greedy": greedy.float().contiguous()}
    save_file(parity, os.path.join(out, "parity.safetensors"))
    print("tiny_qwen2_5_vl:", sorted(os.listdir(out)), tuple(pixels.shape), tuple(feats.shape), greedy[0, ids.shape[1]:].tolist())


def qwen2_5_vl_gguf():
    """tiny_qwen2_5_vl as llama.cpp keeps a Qwen2.5-VL: the language part as a
    "qwen2vl" GGUF and the picture part as a "clip" file with the
    qwen2.5vl_merger projector: norms without a bias, ffn_gate, n_wa_pattern 2
    (block 1 sees the whole picture) and the window size."""
    import gguf
    import numpy as np
    from safetensors.numpy import load_file

    d = os.path.join(HERE, "tiny_qwen2_5_vl")
    cfg = json.load(open(os.path.join(d, "config.json")))
    tc, vc = cfg["text_config"], cfg["vision_config"]
    sd = load_file(os.path.join(d, "model.safetensors"))
    with open(os.path.join(HERE, "tok_spm_scores", "tokens.json"), encoding="utf-8") as f:
        spm_tokens = json.load(f)
    for i, t in ((98, "<|vision_start|>"), (99, "<|vision_end|>"), (100, "<|image_pad|>")):
        spm_tokens[i] = [t, 0.0, 3]
    gpath = os.path.join(HERE, "gguf", "tiny_qwen2_5_vl_f32.gguf")
    w = gguf.GGUFWriter(gpath, "qwen2vl")
    w.add_name("tiny qwen2.5 vl")
    w.add_context_length(tc["max_position_embeddings"])
    w.add_embedding_length(tc["hidden_size"])
    w.add_block_count(tc["num_hidden_layers"])
    w.add_feed_forward_length(tc["intermediate_size"])
    w.add_head_count(tc["num_attention_heads"])
    w.add_head_count_kv(tc["num_key_value_heads"])
    w.add_layer_norm_rms_eps(tc["rms_norm_eps"])
    w.add_rope_freq_base(tc["rope_parameters"]["rope_theta"])
    w.add_rope_dimension_sections(tc["rope_parameters"]["mrope_section"] + [0])
    w.add_vocab_size(tc["vocab_size"])
    w.add_tokenizer_model("llama")
    w.add_token_list([t[0] for t in spm_tokens])
    w.add_token_scores([float(t[1]) for t in spm_tokens])
    w.add_token_types([int(t[2]) for t in spm_tokens])
    w.add_bos_token_id(1)
    w.add_eos_token_id(2)
    w.add_add_bos_token(True)
    tensors = [("token_embd.weight", sd["model.embed_tokens.weight"])]
    for i in range(tc["num_hidden_layers"]):
        p, b = f"model.layers.{i}.", f"blk.{i}."
        tensors += [
            (b + "attn_norm.weight", sd[p + "input_layernorm.weight"]),
            (b + "attn_q.weight", sd[p + "self_attn.q_proj.weight"]),
            (b + "attn_q.bias", sd[p + "self_attn.q_proj.bias"]),
            (b + "attn_k.weight", sd[p + "self_attn.k_proj.weight"]),
            (b + "attn_k.bias", sd[p + "self_attn.k_proj.bias"]),
            (b + "attn_v.weight", sd[p + "self_attn.v_proj.weight"]),
            (b + "attn_v.bias", sd[p + "self_attn.v_proj.bias"]),
            (b + "attn_output.weight", sd[p + "self_attn.o_proj.weight"]),
            (b + "ffn_norm.weight", sd[p + "post_attention_layernorm.weight"]),
            (b + "ffn_gate.weight", sd[p + "mlp.gate_proj.weight"]),
            (b + "ffn_up.weight", sd[p + "mlp.up_proj.weight"]),
            (b + "ffn_down.weight", sd[p + "mlp.down_proj.weight"]),
        ]
    tensors += [("output_norm.weight", sd["model.norm.weight"]), ("output.weight", sd["lm_head.weight"])]
    for name, arr in tensors:
        w.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()

    mpath = os.path.join(HERE, "gguf", "tiny_qwen2_5_vl_mmproj_f32.gguf")
    m = gguf.GGUFWriter(mpath, "clip")
    K = gguf.Keys.ClipVision
    m.add_bool(gguf.Keys.Clip.HAS_VISION_ENCODER, True)
    m.add_string(gguf.Keys.Clip.PROJECTOR_TYPE, gguf.VisionProjectorType.QWEN25VL)
    m.add_uint32(K.IMAGE_SIZE, 560)
    m.add_uint32(K.PATCH_SIZE, vc["patch_size"])
    m.add_uint32(K.EMBEDDING_LENGTH, vc["hidden_size"])
    m.add_uint32(K.FEED_FORWARD_LENGTH, vc["intermediate_size"])
    m.add_uint32(K.BLOCK_COUNT, vc["depth"])
    m.add_uint32(K.Attention.HEAD_COUNT, vc["num_heads"])
    m.add_float32(K.Attention.LAYERNORM_EPS, 1e-6)
    m.add_bool(K.USE_SILU, True)
    m.add_uint32(K.N_WA_PATTERN, vc["fullatt_block_indexes"][0] + 1)
    m.add_uint32(K.WINDOW_SIZE, vc["window_size"])
    m.add_uint32(K.IMAGE_MIN_PIXELS, 64)
    m.add_uint32(K.IMAGE_MAX_PIXELS, 4096)
    m.add_array(K.IMAGE_MEAN, [0.48145466, 0.4578275, 0.40821073])
    m.add_array(K.IMAGE_STD, [0.26862954, 0.26130258, 0.27577711])
    e = vc["hidden_size"]
    vis = []
    pe = sd["visual.patch_embed.proj.weight"]
    vis += [("v.patch_embd.weight", pe[:, :, 0]), ("v.patch_embd.weight.1", pe[:, :, 1])]
    for i in range(vc["depth"]):
        p, b = f"visual.blocks.{i}.", f"v.blk.{i}."
        qkv_w, qkv_b = sd[p + "attn.qkv.weight"], sd[p + "attn.qkv.bias"]
        for j, x in enumerate(("attn_q", "attn_k", "attn_v")):
            vis += [(b + x + ".weight", qkv_w[j * e:(j + 1) * e]), (b + x + ".bias", qkv_b[j * e:(j + 1) * e])]
        vis += [(b + "ln1.weight", sd[p + "norm1.weight"]), (b + "ln2.weight", sd[p + "norm2.weight"])]
        for hf, g in (("attn.proj", "attn_out"), ("mlp.gate_proj", "ffn_gate"), ("mlp.up_proj", "ffn_up"), ("mlp.down_proj", "ffn_down")):
            vis += [(b + g + ".weight", sd[p + hf + ".weight"]), (b + g + ".bias", sd[p + hf + ".bias"])]
    vis += [("v.post_ln.weight", sd["visual.merger.ln_q.weight"])]
    for hf, g in (("visual.merger.mlp.0", "mm.0"), ("visual.merger.mlp.2", "mm.2")):
        vis += [(g + ".weight", sd[hf + ".weight"]), (g + ".bias", sd[hf + ".bias"])]
    for name, arr in vis:
        m.add_tensor(name, np.ascontiguousarray(arr, dtype=np.float32))
    m.write_header_to_file()
    m.write_kv_data_to_file()
    m.write_tensors_to_file()
    m.close()
    print("gguf/tiny_qwen2_5_vl_f32.gguf:", os.path.getsize(gpath), "bytes; gguf/tiny_qwen2_5_vl_mmproj_f32.gguf:", os.path.getsize(mpath), "bytes")

def load_file_keys(path):
    from safetensors import safe_open
    with safe_open(path, "pt") as f:
        return list(f.keys())


def t5_gguf():
    """The tiny T5s as llama.cpp's converter writes them ("t5"): its tensor
    names (token_embd, enc./dec.blk.N.attn_q/k/v/o, attn_rel_b in block 0,
    cross_attn_*, ffn_gate/up/down, the stacks' output_norm, output when the
    output layer is not tied) and keys. llama.cpp fixes the farthest bucket
    distance at 128, so the test compares with the folder read at 128."""
    import json
    import gguf
    from safetensors.numpy import load_file

    for fam in ("t5", "flan_t5"):
        d = os.path.join(HERE, f"tiny_{fam}")
        cfg = json.load(open(os.path.join(d, "config.json")))
        st = load_file(os.path.join(d, "model.safetensors"))
        gated = cfg["feed_forward_proj"].startswith("gated")
        w = gguf.GGUFWriter(os.path.join(d, f"tiny_{fam}.gguf"), "t5")
        w.add_context_length(512)
        w.add_embedding_length(cfg["d_model"])
        w.add_feed_forward_length(cfg["d_ff"])
        w.add_block_count(cfg["num_layers"])
        w.add_uint32("t5.decoder_block_count", cfg["num_decoder_layers"])
        w.add_head_count(cfg["num_heads"])
        w.add_key_length(cfg["d_kv"])
        w.add_value_length(cfg["d_kv"])
        w.add_layer_norm_eps(cfg["layer_norm_epsilon"])
        w.add_layer_norm_rms_eps(cfg["layer_norm_epsilon"])
        w.add_relative_attn_buckets_count(cfg["relative_attention_num_buckets"])
        w.add_decoder_start_token_id(cfg["decoder_start_token_id"])
        w.add_eos_token_id(cfg["eos_token_id"])
        w.add_file_type(0)

        def name(hf):
            simple = {"shared.weight": "token_embd.weight", "lm_head.weight": "output.weight",
                      "encoder.final_layer_norm.weight": "enc.output_norm.weight",
                      "decoder.final_layer_norm.weight": "dec.output_norm.weight"}
            if hf in simple:
                return simple[hf]
            stack, _, i, _, layer, part = hf[:-len(".weight")].split(".", 5)
            s = "enc" if stack == "encoder" else "dec"
            ff = "1" if s == "enc" else "2"
            if layer == ff:
                part = {"layer_norm": "ffn_norm", "DenseReluDense.wi_0": "ffn_gate", "DenseReluDense.wi_1": "ffn_up",
                        "DenseReluDense.wi": "ffn_up", "DenseReluDense.wo": "ffn_down"}[part]
            elif layer == "0":
                part = {"layer_norm": "attn_norm", "SelfAttention.relative_attention_bias": "attn_rel_b"}.get(
                    part, "attn_" + part.split(".")[-1])
            else:
                part = {"layer_norm": "cross_attn_norm"}.get(part, "cross_attn_" + part.split(".")[-1])
            return f"{s}.blk.{i}.{part}.weight"

        for hf, t in st.items():
            w.add_tensor(name(hf), t.astype("float32"))
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        print(f"tiny_{fam}.gguf:", gated, len(st), "tensors")


UNIGRAM_TEXTS = [
    "Hello world, this is T5.",
    "translate English to German: The house is wonderful.",
    "สวัสดีครับ วันนี้อากาศดีมาก",
    "ภาษาไทยไม่มีช่องว่างระหว่างคำ",
    "Ｆｕｌｌ－ｗｉｄｔｈ ＡＢＣ １２３ and ① ② ﬁ ligature",
    "numbers 3.14159 and 2026-12-08, emoji 😀🎉👍🏽",
    "  leading and   many   spaces  ",
    "café naïve résumé Ångström",
    "unknown 漢字 and ☃ snowman",
    "",
]


def unigram():
    """A small SentencePiece Unigram model trained here (nmt_nfkc normalization,
    whose precompiled charsmap tokenizer.json carries), as T5 and its kin use,
    the same model as transformers' T5TokenizerFast writes it (tokenizer.json)
    and as llama.cpp's converter keeps it in a GGUF file (vocab, scores, token
    types and the charsmap), and the token numbers sentencepiece gives each of
    UNIGRAM_TEXTS (no </s> added), which the fast tokenizer must agree with."""
    import json
    import gguf
    import sentencepiece as spm
    import transformers as tf

    out = os.path.join(HERE, "tiny_unigram")
    os.makedirs(out, exist_ok=True)
    corpus = os.path.join(out, "corpus.txt")
    lines = UNIGRAM_TEXTS[:-1] * 3 + [
        "The quick brown fox jumps over the lazy dog.", "Machine learning in BASIC is fun.",
        "ทดสอบการตัดคำภาษาไทยด้วยโมเดลขนาดเล็ก", "ตัวเลข ๑๒๓ และ 456", "summarize: a short text about models.",
        "question: what is the capital of France? context: Paris is the capital.",
    ] * 5
    with open(corpus, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    prefix = os.path.join(out, "spiece")
    spm.SentencePieceTrainer.train(input=corpus, model_prefix=prefix, vocab_size=150, model_type="unigram",
                                   character_coverage=0.98, pad_id=0, eos_id=1, unk_id=2, bos_id=-1,
                                   normalization_rule_name="nmt_nfkc", minloglevel=2)
    os.remove(corpus)
    os.remove(prefix + ".vocab")
    sp = spm.SentencePieceProcessor(model_file=prefix + ".model")
    # transformers' own converter from the sentencepiece model, as T5's
    # tokenizer.json files on the Hub were made (no <extra_id_N> added here)
    from transformers.convert_slow_tokenizer import T5Converter

    class Slow:
        vocab_file = prefix + ".model"
        _extra_ids = 0

        def convert_tokens_to_ids(self, token):
            return sp.piece_to_id(token)

    tok = T5Converter(Slow()).converted()
    tok.save(os.path.join(out, "tokenizer.json"))
    expected = []
    for text in UNIGRAM_TEXTS:
        ids = sp.encode(text)
        fast = tok.encode(text, add_special_tokens=False).ids
        assert ids == fast, (text, ids, fast)
        expected.append({"text": text, "ids": ids, "decoded": sp.decode(ids)})
    with open(os.path.join(out, "expected.json"), "w", encoding="utf-8") as f:
        json.dump(expected, f, ensure_ascii=False, indent=1)

    # llama.cpp's T5 vocabulary: tokenizer.ggml.model "t5", the pieces, their
    # scores and types (1 normal, 2 unknown, 3 control, 6 byte), and the charsmap
    proto = sp.serialized_model_proto()
    from sentencepiece import sentencepiece_model_pb2 as pb
    m = pb.ModelProto()
    m.ParseFromString(proto)
    w = gguf.GGUFWriter(os.path.join(out, "vocab.gguf"), "t5")
    w.add_tokenizer_model("t5")
    kinds = {1: 1, 2: 2, 3: 3, 4: 4, 5: 5, 6: 6}
    w.add_token_list([p.piece.encode("utf-8") for p in m.pieces])
    w.add_token_scores([p.score for p in m.pieces])
    w.add_token_types([kinds.get(p.type, 1) for p in m.pieces])
    w.add_add_space_prefix(m.normalizer_spec.add_dummy_prefix)
    w.add_remove_extra_whitespaces(m.normalizer_spec.remove_extra_whitespaces)
    w.add_precompiled_charsmap(m.normalizer_spec.precompiled_charsmap)
    w.add_unk_token_id(2)
    w.add_eos_token_id(1)
    w.add_pad_token_id(0)
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()
    os.remove(prefix + ".model")
    print("tiny_unigram:", sorted(os.listdir(out)), len(m.pieces), "pieces")


PARTS = {"gpt2": tiny_gpt2, "bpe": bpe, "configs": configs, "quant": quant, "decoders": tiny_decoders,
         "tokenizers": tokenizers_newer, "gguf": gguf_files, "templates": chat_templates, "mixtral": tiny_mixtral,
         "rope": rope_scaling, "gguf_lowbit": gguf_lowbit, "gemma23": tiny_gemma23, "deepseek": tiny_deepseek,
         "real_yarn": real_yarn,
         "deepseek_yarn": lambda: tiny_deepseek({"deepseek_v3_yarn"}),
         "gguf_k": lambda: gguf_lowbit({"q4_k", "q5_k", "q6_k"}),
         "lora_deepseek": lambda: lora_reference(["deepseek_v2", "deepseek_v3"]),
         "lora": lora_reference, "lora_experts": lora_experts, "falcon": tiny_falcon,
         "lora_falcon": lambda: lora_reference(["falcon_new"]), "lora_falcon_rw": lambda: lora_reference(["falcon_rw"]), "mamba": tiny_mamba, "t5": tiny_t5, "t5_gguf": t5_gguf, "rwkv": tiny_rwkv, "unigram": unigram, "gemma3_vision": tiny_gemma3_vision, "gemma3_vision_gguf": gemma3_vision_gguf, "llava": tiny_llava, "llava_gguf": llava_gguf, "qwen2_vl": tiny_qwen2_vl, "qwen2_vl_gguf": qwen2_vl_gguf, "qwen2_5_vl": tiny_qwen2_5_vl, "qwen2_5_vl_gguf": qwen2_5_vl_gguf}
# made only when named: a real model, and parts of others that remake only what is new
ON_REQUEST = {"real_yarn", "deepseek_yarn", "gguf_k", "lora_deepseek", "lora_experts", "lora_falcon", "lora_falcon_rw"}

if __name__ == "__main__":
    import sys

    # with no names every part but those ON_REQUEST is made; name parts to
    # remake only those (python make_fixtures.py configs quant decoders)
    names = sys.argv[1:] or [n for n in PARTS if n not in ON_REQUEST]
    unknown = [n for n in names if n not in PARTS]
    if unknown:
        raise SystemExit(f"unknown part(s) {unknown}; choose from {list(PARTS)}")
    for n in names:
        PARTS[n]()
