CREATE SEQUENCE game_id_sequence MINVALUE 0 START 0 MAXVALUE 2147483647;

CREATE TABLE db_info (
  name VARCHAR PRIMARY KEY,
  value VARCHAR
);

INSERT INTO db_info (name, value) VALUES ('schema_version', '2');

CREATE TABLE games (
  event VARCHAR,
  site VARCHAR,
  round VARCHAR,
  fen VARCHAR,

  white VARCHAR,
  black VARCHAR,
  white_rating SMALLINT,
  black_rating SMALLINT,
  white_title VARCHAR,
  black_title VARCHAR,

  result VARCHAR,
  time_control VARCHAR,

  ply_count USMALLINT,
  utc_timestamp TIMESTAMP,
  movedata BLOB,
  annotations BLOB,
  other VARCHAR,
  id INTEGER PRIMARY KEY DEFAULT nextval('game_id_sequence')
);
