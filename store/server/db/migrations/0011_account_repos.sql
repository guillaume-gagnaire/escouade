CREATE TABLE "account_repos" (
	"account_id" integer NOT NULL,
	"installation_id" bigint NOT NULL,
	"repo_id" bigint NOT NULL,
	"admin" boolean,
	"checked_at" timestamp with time zone,
	CONSTRAINT "account_repos_account_id_installation_id_repo_id_pk" PRIMARY KEY("account_id","installation_id","repo_id")
);
--> statement-breakpoint
ALTER TABLE "account_repos" ADD CONSTRAINT "account_repos_account_id_accounts_id_fk" FOREIGN KEY ("account_id") REFERENCES "public"."accounts"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "account_repos" ADD CONSTRAINT "account_repos_installation_id_installations_id_fk" FOREIGN KEY ("installation_id") REFERENCES "public"."installations"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "account_repos_repo" ON "account_repos" USING btree ("repo_id");--> statement-breakpoint
-- The accounts already attached to an installation keep its repositories in their view, without a word on their
-- rights (admin null): GitHub is asked at their next submission, publication or take-over, and when a token refreshes.
INSERT INTO "account_repos" ("account_id", "installation_id", "repo_id") SELECT ai."account_id", ir."installation_id", ir."repo_id" FROM "account_installations" ai JOIN "installation_repos" ir ON ir."installation_id" = ai."installation_id" ON CONFLICT DO NOTHING;
