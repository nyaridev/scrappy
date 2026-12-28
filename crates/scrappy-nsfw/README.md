# scrappy-nsfw

Says how likely a picture is NSFW, from 0 to 1, without sending it anywhere.

`model.bin` is [Marqo/nsfw-image-detection-384](https://huggingface.co/Marqo/nsfw-image-detection-384) by Marqo, under
the Apache License 2.0 (`LICENSE-MODEL.txt`, which every package of Scrappy holds). **Changed from the original:**
`pack.py` rounds its values to 8 bits, which takes it from 22 to 6 MB. On 63 public pictures the answers moved by 0.2
points of 100 on average, and by 3.3 at most.

The code is Scrappy's own, under its MIT license. To pack the model again:

```
python pack.py <model.safetensors>
```

It prints the number `src/lib.rs` tests against.
