import argparse
import math
import time

import numpy as np
import torch
from torch import nn

HIDDEN = 128
SCALE = 400
QA = 255
QB = 64
EVAL_WEIGHT = 0.9

RECORD = np.dtype([("board", "u1", 32), ("eval", "<i2"), ("result", "u1"), ("val", "u1")])


class Net(nn.Module):
    def __init__(self):
        super().__init__()
        self.hidden = nn.Linear(768, HIDDEN)
        self.out = nn.Linear(2 * HIDDEN, 1)

    def forward(self, ours, theirs):
        both = torch.cat([self.hidden(ours), self.hidden(theirs)], dim=1)
        return self.out(both.clamp(0, 1).square()).squeeze(1)


def features(board):
    squares = torch.stack([board & 15, board >> 4], dim=2).view(-1, 1, 64)
    codes = torch.arange(1, 13, device=board.device, dtype=torch.uint8).view(1, 12, 1)
    ours = (squares == codes).float()
    theirs = ours.roll(6, dims=1).view(-1, 12, 8, 8).flip(2)
    return ours.flatten(1), theirs.flatten(1)


def loss_of(net, batch, device):
    board = torch.from_numpy(batch["board"].copy()).to(device)
    score = torch.from_numpy(batch["eval"].astype(np.float32)).to(device)
    result = torch.from_numpy(batch["result"].astype(np.float32) / 2).to(device)
    target = EVAL_WEIGHT * torch.sigmoid(score / SCALE) + (1 - EVAL_WEIGHT) * result
    return (torch.sigmoid(net(*features(board))) - target).square().mean()


def export(net, path):
    def quantize(t, scale, kind):
        return np.round(t.detach().cpu().numpy() * scale).astype(kind).tobytes()

    with open(path, "wb") as f:
        f.write(quantize(net.hidden.weight.T, QA, "<i2"))
        f.write(quantize(net.hidden.bias, QA, "<i2"))
        f.write(quantize(net.out.weight, QB, "<i2"))
        f.write(quantize(net.out.bias, QA * QB, "<i4"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("data")
    parser.add_argument("output")
    parser.add_argument("--epochs", type=int, default=30)
    parser.add_argument("--batch", type=int, default=16384)
    args = parser.parse_args()

    device = "mps" if torch.backends.mps.is_available() else "cpu"
    rng = np.random.default_rng(0)
    torch.manual_seed(0)

    data = np.fromfile(args.data, dtype=RECORD)
    is_val = data["val"] == 1
    val, train = data[is_val], data[~is_val]
    del data
    print(f"{len(train):,} training and {len(val):,} validation positions on {device}", flush=True)

    net = Net().to(device)
    steps = args.epochs * (len(train) // args.batch)
    optimizer = torch.optim.Adam(net.parameters(), lr=1e-3)
    schedule = torch.optim.lr_scheduler.LambdaLR(
        optimizer, lambda s: 0.01 + 0.99 * (1 + math.cos(math.pi * s / steps)) / 2
    )

    for epoch in range(args.epochs):
        start = time.time()
        order = rng.permutation(len(train)).astype(np.int32)
        total = torch.zeros((), device=device)
        batches = len(train) // args.batch
        for i in range(batches):
            batch = train[order[i * args.batch : (i + 1) * args.batch]]
            loss = loss_of(net, batch, device)
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
            schedule.step()
            with torch.no_grad():
                net.hidden.weight.clamp_(-127 / QB, 127 / QB)
                net.out.weight.clamp_(-127 / QB, 127 / QB)
                total += loss.detach()

        with torch.no_grad():
            chunks = [val[i : i + args.batch] for i in range(0, len(val), args.batch)]
            val_loss = sum(loss_of(net, c, device).item() * len(c) for c in chunks) / len(val)
        export(net, args.output)
        print(
            f"epoch {epoch + 1}/{args.epochs}  train {total.item() / batches:.5f}  "
            f"val {val_loss:.5f}  {time.time() - start:.0f}s",
            flush=True,
        )


if __name__ == "__main__":
    main()
