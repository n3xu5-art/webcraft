-- Written by WebCraft from the site's backend. 0001: one table per collection.

CREATE TABLE "messages" (
  "id" TEXT PRIMARY KEY NOT NULL,
  "name" TEXT NOT NULL CHECK (length("name") BETWEEN 1 AND 100),
  "email" TEXT NOT NULL CHECK (length("email") <= 254),
  "message" TEXT NOT NULL CHECK (length("message") BETWEEN 1 AND 5000),
  "topic" TEXT CHECK ("topic" IN ('general', 'press'))
);
