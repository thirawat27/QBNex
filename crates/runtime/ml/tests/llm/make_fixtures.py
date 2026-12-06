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


if __name__ == "__main__":
    tiny_gpt2()
    bpe()
