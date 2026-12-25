# Day slot

Interface: a part of the day template. Fields `title`, `order`, `minutes`, `track` (the stream of topics), `from_week` and `to_week`, `days` (`mon` … `sun`) and `note`. A slot without a track is time without a topic, such as reviewing the mistake log: there the block shows the mistakes due for review. The field `codes` lists topic codes, comma-separated: when set, the slot takes the next of these topics instead of its track. The track `repeat` takes topics to repeat from every track.
