# Used by copy-postgres.sh and compare-postgres.sh. It only reads. SNAPSHOT (optional): look at exactly this frozen moment.
export LC_ALL=C
sql() { PGOPTIONS='-c default_transaction_read_only=on -c statement_timeout=0 -c search_path=pg_catalog' psql -X -v ON_ERROR_STOP=1 -qAt -F $'\t' "$@"; }
sorted() { sort -t $'\t' -k1,1; } # by name, the way join wants it
ours() { echo "$1 !~ '^pg_' and $1 <> 'information_schema'"; }

# One line for each table: name, number of rows, two sums made from a fingerprint of every row. The order of the rows doesn't matter, and a row
# that exists twice changes the sums. Bytes (files, recordings) are fingerprinted first, so a row of 64 MB is not turned into text.
# row_security = off: whoever may not see all rows gets an error here, never a smaller number.
content() {
  { echo "begin isolation level repeatable read, read only;"; [ -z "${SNAPSHOT:-}" ] || echo "set transaction snapshot '$SNAPSHOT';"; cat <<SQL; } | sql -d "$1" | sorted
set timezone = 'UTC'; set datestyle = 'ISO'; set intervalstyle = 'postgres'; set extra_float_digits = 3; set bytea_output = 'hex'; set row_security = off;
select format('select %L, count(*), coalesce(sum((''x'' || substr(h, 1, 15))::bit(60)::bigint::numeric), 0), coalesce(sum((''x'' || substr(h, 16, 15))::bit(60)::bigint::numeric), 0) from (select md5(row(%s)::text) h from only %I.%I t) s',
  n.nspname || '.' || c.relname,
  (select string_agg(format(case when a.atttypid = 'bytea'::regtype then 'md5(t.%I)' else 't.%I' end, a.attname), ', ' order by a.attname) from pg_attribute a
     where a.attrelid = c.oid and a.attnum > 0 and not a.attisdropped), n.nspname, c.relname)
from pg_class c join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r' and $(ours n.nspname) and exists (select 1 from pg_attribute a where a.attrelid = c.oid and a.attnum > 0 and not a.attisdropped)
\gexec
SQL
}

# After a restore Postgres writes ((a AND b) AND c) as (a AND b AND c), and the same with OR. That means the same, so the inner brackets go away
# on both sides. Only AND directly inside AND, or OR inside OR: every other bracket counts. Texts, names and functions stay as they are.
same_brackets() {
  perl -0777 -pe 'next if /[\x01\x02]/; my (@text, %inner);
    my $put = sub { push @text, $_[0]; "\x01$#text\x02" };
    s/(^--[^\n]*|\$(\w*)\$.*?\$\2\$|\x27[^\x27]*\x27|"[^"]*")/$put->($1)/gmse;
    my $one = qr/(?:EXISTS )?(?!(?:AND|OR|NOT)\b)\S+/;
    1 while s{\(([^()]*)\)}{
      my $in = $1; my $token;
      my ($kind) = grep { $in =~ m/^$one(?: $_ $one)+$/ } "AND", "OR";
      if ($kind) { $in = join " $kind ", map { m/^\x01(\d+)\x02$/ && $inner{$1} && $inner{$1}[0] eq $kind ? $inner{$1}[1] : $_ } split / $kind /, $in }
      $token = $put->("($in)"); $inner{$#text} = [$kind, $in] if $kind; $token }ge;
    1 while s/\x01(\d+)\x02/$text[$1]/g;'
}

# Everything that is not rows: tables, columns, types, keys, indexes, triggers, functions, views and row rules, as pg_dump writes them.
# Who owns something and who may use it is in rights(). Postgres 18 gives every NOT NULL a name, older ones don't, so these names don't count.
shape() {
  PGOPTIONS='-c default_transaction_read_only=on' pg_dump --schema-only --no-owner --no-privileges ${SNAPSHOT:+--snapshot="$SNAPSHOT"} "$1" |
    grep -vE '^(SET (statement_timeout|lock_timeout|idle_in_transaction_session_timeout|transaction_timeout|client_encoding|standard_conforming_strings|check_function_bodies|xmloption|client_min_messages|row_security|default_tablespace|default_table_access_method) |SELECT pg_catalog.set_config|.(un)?restrict |-- Dumped )' | perl -0777 -ne 's/^( .*?) CONSTRAINT ("[^"]+"|\w+) NOT NULL/$1 NOT NULL/mg; print join("\n", sort(split(/\n(?=--\n-- Name: )/)))' | same_brackets
}

# The last number each counter gave out.
counters() { sql -d "$1" -c "select schemaname || '.' || sequencename, coalesce(last_value, 0) from pg_sequences" | sorted; }

extensions() { sql -d "$1" -c "select extname, extversion from pg_extension where extname <> 'plpgsql'" | sorted; }

# Encoding and sorting. utf8 and UTF-8 are two spellings of the same thing.
language() { sql -d "$1" -c "select 'encoding', pg_encoding_to_char(encoding) from pg_database where datname = current_database() union all
  select 'sorting', datcollate || ' ' || datctype from pg_database where datname = current_database()" | sed 's/[uU][tT][fF]-*8/UTF-8/g'; }

# Who may do what, apart from the owner. The last line type are rights for tables that are made later.
rights() {
  sql -d "$1" <<SQL | sort
with things as (
  select 'schema' kind, nspname::text name, nspowner owner, coalesce(nspacl, acldefault('n', nspowner)) acl from pg_namespace where $(ours nspname)
  union all select 'table', c.oid::regclass::text, relowner, coalesce(relacl, acldefault('r', relowner)) from pg_class c join pg_namespace n on n.oid = relnamespace where relkind in ('r','p','v','m') and $(ours nspname)
  union all select 'counter', c.oid::regclass::text, relowner, coalesce(relacl, acldefault('s', relowner)) from pg_class c join pg_namespace n on n.oid = relnamespace where relkind = 'S' and $(ours nspname)
  union all select 'column', attrelid::regclass::text || '.' || attname::text, relowner, attacl from pg_attribute join pg_class c on c.oid = attrelid join pg_namespace n on n.oid = relnamespace where attacl is not null and $(ours nspname)
  union all select 'function', p.oid::regprocedure::text, proowner, coalesce(proacl, acldefault('f', proowner)) from pg_proc p join pg_namespace n on n.oid = pronamespace where $(ours nspname)
    and not exists (select 1 from pg_depend d where d.objid = p.oid and d.deptype = 'e')
  union all select 'later ' || defaclobjtype::text, coalesce(nspname, 'everywhere'), defaclrole, defaclacl from pg_default_acl left join pg_namespace n on n.oid = defaclnamespace)
select kind, name, case when grantee = 0 then 'everybody' else pg_get_userbyid(grantee) end, privilege_type, is_grantable from things, aclexplode(acl)
where grantee <> owner and not (kind = 'function' and grantee = 0) and not (kind = 'schema' and name = 'public' and grantee = 0);
SQL
}

# Users that row rules name. They must exist in the new database, or the rules can't be made.
rule_users() { sql -d "$1" -c "select distinct r from pg_policies, unnest(roles) r where r <> 'public' order by 1"; }

# Columns and code that use numbers of the old server itself (transaction numbers, log positions). A copy keeps the values, but the new server
# counts from the beginning again, so "everything after number N" can go wrong.
server_numbers() {
  sql -d "$1" -c "select format('column %s.%s', a.attrelid::regclass, a.attname) from pg_attribute a join pg_class c on c.oid = a.attrelid join pg_namespace n on n.oid = c.relnamespace
      where c.relkind in ('r','p') and a.attnum > 0 and not a.attisdropped and $(ours n.nspname) and a.atttypid in ('xid'::regtype, 'xid8'::regtype, 'pg_lsn'::regtype, 'pg_snapshot'::regtype, 'txid_snapshot'::regtype)
    union all select 'default of ' || d.adrelid::regclass::text from pg_attrdef d where pg_get_expr(d.adbin, d.adrelid) ~ 'txid_|pg_current_(xact|snapshot|wal)'
    union all select 'function ' || p.oid::regprocedure::text from pg_proc p join pg_namespace n on n.oid = p.pronamespace where $(ours n.nspname) and p.prosrc ~ 'txid_|pg_current_(xact|snapshot|wal)'"
}

# Rows written since the server's numbers began. When this changes after the copy, somebody has written to the old database.
writes() { sql -d "$1" -c "select coalesce(sum(n_tup_ins + n_tup_upd + n_tup_del), 0) from pg_stat_user_tables"; }

# differences FOLDER: compares old.* with new.* there, for the kinds that exist. 0 = the same.
differences() {
  local d="$1" bad=0 behind
  if [ -e "$d/new.content" ] && ! cmp -s "$d/old.content" "$d/new.content"; then
    bad=1; echo "DIFFERENT CONTENT in these tables (old rows, new rows):"
    join -t $'\t' -a1 -a2 -e missing -o 0,1.2,2.2,1.3,2.3,1.4,2.4 "$d/old.content" "$d/new.content" | awk -F'\t' '$2!=$3||$4!=$5||$6!=$7{print "  " $1 ": " $2 ", " $3}'
  fi
  if [ -e "$d/new.shape" ] && ! diff "$d/old.shape" "$d/new.shape" > "$d/shape.diff"; then
    bad=1; echo "DIFFERENT STRUCTURE (< old, > new), all of it is in $d/shape.diff:"; grep '^[<>]' "$d/shape.diff" | head -10; fi
  if [ -e "$d/new.extensions" ] && [ -n "$(join -v1 <(cut -f1 "$d/old.extensions") <(cut -f1 "$d/new.extensions"))" ]; then bad=1; echo "MISSING EXTENSIONS: $(join -v1 <(cut -f1 "$d/old.extensions") <(cut -f1 "$d/new.extensions") | xargs)"; fi
  if [ -e "$d/new.counters" ]; then
    behind=$(join -t $'\t' -a1 -e missing -o 0,1.2,2.2 "$d/old.counters" "$d/new.counters" | awk -F'\t' '$3=="missing"||$3+0<$2+0{print "  " $1 ": " $2 ", " $3}')
    [ -z "$behind" ] || { bad=1; echo "COUNTERS BEHIND (old, new). New records would get numbers that are already used:"; echo "$behind"; }
  fi
  return "$bad"
}
