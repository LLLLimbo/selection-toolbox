-- v2.1: Persist selling-point & warning tags on recommendations for queue cards & HTML export
ALTER TABLE recommendations ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE recommendations ADD COLUMN warn_tags_json TEXT NOT NULL DEFAULT '[]';
