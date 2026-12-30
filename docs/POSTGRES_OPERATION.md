# PostgreSQL로 마당 운영하기

장부를 자료 폴더의 파일 대신 PostgreSQL에 두는 방법이다. 왜 이렇게 만들었는지는 [설계](POSTGRES.md)에 있다. PostgreSQL 18에서 확인했다.

**아직 회사의 실제 장부로 오래 써 보지 않았다.** 복사본으로 먼저 써 보고, 돌아갈 길([옮기기](#3-옮기기))과 백업을 확인한 뒤에 정한다.

**먼저 알 것 네 가지**

- 마당은 **같은 컴퓨터의** PostgreSQL에만 연결한다(`127.0.0.1`이나 `::1`). 연결을 암호화하지 않기 때문이다. 다른 컴퓨터에 있으면 [SSH 터널](#다른-컴퓨터의-postgresql)을 쓴다.
- 자료 폴더는 그대로 필요하다. 모듈의 파일과 허락이 거기에 있다. **데이터베이스와 자료 폴더는 한 벌이다.** 짝이 다르면 마당이 시작하지 않는다.
- 표를 SQL로 고치지 않는다. 마당은 그 변경을 모르고, 다음에 그 줄을 저장할 때 덮어쓴다.
- 마당 하나만 데이터베이스를 쓸 수 있다. 둘째는 시작하지 못한다.

## 1. 데이터베이스 만들기

PostgreSQL의 관리자로 한 번 한다. 비밀번호는 `\password`가 물어본다.

```
create role madang login;
\password madang
create database madang owner madang;
revoke connect on database madang from public;
```

`password_encryption`은 기본값인 `scram-sha-256`이어야 한다. `pg_hba.conf`에서 `127.0.0.1`의 방법도 `scram-sha-256`이어야 한다. 마당은 `md5`, `password`를 거절한다. 거래를 잃을 수 있는 설정(`fsync = off`, `synchronous_commit = off`)도 거절한다.

비밀번호를 **나만 읽는 파일**에 적어 둔다. 자료 폴더의 밖에 두면 백업에 섞이지 않는다.

```
install -m 600 /dev/null ~/madang-db-password
vi ~/madang-db-password
```

## 2. 시작하기

```
madang --data ~/madang-data \
    --database postgres://madang@127.0.0.1:5432/madang \
    --database-password-file ~/madang-db-password
```

환경 변수 `MADANG_DATABASE`, `MADANG_DATABASE_PASSWORD_FILE`로 적어도 된다. 파일 대신 `MADANG_DATABASE_PASSWORD`에 비밀번호를 줄 수도 있다. 명령줄에는 비밀번호를 적을 자리가 없다.

새 자료 폴더와 빈 데이터베이스이면 새로 시작한다. **쓰던 자료가 폴더의 파일에 있으면 시작하지 않는다.** 아래의 옮기기를 먼저 한다.

## 3. 옮기기

두 방향 모두 서버를 멈추고 한다. 옮긴 뒤 전부 다시 읽어 견주고, 하나라도 다르면 그만둔다. **어느 쪽도 원래 자료를 지우지 않는다.** 도중에 꺼졌으면 같은 명령을 다시 하면 된다.

파일에서 PostgreSQL로. 데이터베이스는 비어 있어야 한다.

```
madang --move-to-postgres --data ~/madang-data --database … --database-password-file …
```

전의 파일은 `backups/files-날짜`로 간다. 이제부터 `--database`를 빠뜨리면 마당이 시작하지 않는다. 옛 장부를 잘못 여는 일을 막는다.

PostgreSQL에서 파일로:

```
madang --move-to-files --data ~/madang-data --database … --database-password-file …
```

이제부터 `--database` 없이 시작한다. 데이터베이스에는 그때의 자료가 남는다. 다시 PostgreSQL로 옮길 때에는 새 데이터베이스를 쓴다.

옮긴 뒤 장부가 맞는지 보려면 `--check-data`를 쓴다. 자료를 모두 읽어 계산과 제약을 확인하고 끝난다. 백업을 확인할 때에도 쓴다.

```
madang --check-data --data ~/madang-data --database … --database-password-file …
```

## 4. 백업

**데이터베이스와 자료 폴더를 함께** 받는다. 일하는 동안 받아도 된다.

```
pg_dump -h 127.0.0.1 -U madang -Fc -f madang.dump madang
tar -czf madang-data.tgz -C ~ madang-data
```

- 둘 사이에 모듈을 설치하거나 바꾸지 않는다. 모듈과 자료의 모양이 어긋난다.
- 백업에는 모든 회사의 자료와 비밀번호의 해시가 들어 있다. 장부와 똑같이 지킨다.
- `pg_dump`는 받은 순간까지만 되돌린다. 하루에 한 번 받으면 하루치를 잃을 수 있다. 그것이 안 되면 PostgreSQL 문서의 "Continuous Archiving"대로 기본 백업과 WAL 보관을 쓰거나, 아래의 복제본을 둔다.

되돌리기. 새 데이터베이스와 새 폴더에 푼다. 역할 `madang`이 있어야 한다.

```
createdb -h 127.0.0.1 -U postgres -O madang madang_restored
pg_restore -h 127.0.0.1 -U madang --no-owner --exit-on-error -d madang_restored madang.dump
mkdir ~/restored && tar -xzf madang-data.tgz -C ~/restored
madang --check-data --data ~/restored/madang-data \
    --database postgres://madang@127.0.0.1:5432/madang_restored --database-password-file …
```

`자료가 모두 맞습니다.`가 나오면, 진짜로 이것으로 일을 이어 갈 때는 켜기 전에 한 번 더 돌린다.

```
madang --after-restore --data ~/restored/madang-data \
    --database postgres://madang@127.0.0.1:5432/madang_restored --database-password-file …
```

바깥 연결과 사원 동기화의 토큰을 모두 없애고, 보내려고 기다리던 편지를 `모르겠다`로 둔다. 백업 뒤에 없앤 토큰이 되살아나고 이미 보낸 편지가 다시 나가는 것을 막는다. **백업 뒤에 바꾼 비밀번호와 막은 계정도 옛날로 돌아가 있다.** 그것은 손으로 다시 한다. 연결 프로그램의 기록은 되돌리지 않는다([까닭](CONNECTIONS.md#옛-백업으로-돌아갔을-때)). 파일에 저장하는 마당도 같다.

그다음 그 폴더와 데이터베이스로 시작한다. **한 달에 한 번은 이렇게 풀어 본다.** 풀어 보지 않은 백업은 백업인지 알 수 없다. 원래 마당이 아직 켜져 있으면 두 장부가 따로 자란다. 하나만 쓴다.

## 5. 복제본과 이어받기

원본이 죽었을 때 다른 컴퓨터에서 바로 잇는 방법이다. 복제는 PostgreSQL이 한다.

**미리 해 둘 것**

1. 원본에서 복제용 역할을 만들고, `pg_hba.conf`에 예비 컴퓨터를 적은 뒤 `select pg_reload_conf();`를 한다. 컴퓨터 사이의 복제는 PostgreSQL의 TLS를 켜고 `hostssl`로 적는다.

   ```
   create role copying login replication;
   \password copying
   ```

   ```
   hostssl  replication  copying  예비의-주소/32  scram-sha-256
   ```

2. 예비 컴퓨터의 빈 자료 폴더에 복제본을 만들고 PostgreSQL을 켠다. `-R`이 원본의 주소를 적어 준다.

   ```
   pg_basebackup -h 원본의-주소 -U copying -D "$PGDATA" -R -X stream -C -S spare
   ```

3. 원본에서 잇고 있는지 본다. `streaming`이 나와야 한다.

   ```
   select application_name, state, sync_state from pg_stat_replication;
   ```

4. 자료 폴더도 예비 컴퓨터에 복사한다(`rsync -a --delete`). **모듈을 바꿀 때마다 다시 한다.** 마당 프로그램과 비밀번호 파일도 둔다.

기본 복제는 비동기다. 원본이 죽는 순간의 마지막 몇 거래는 "저장했다"고 답했어도 복제본에 없을 수 있다. 그것이 안 되면 원본에 다음을 적는다. 그러면 저장마다 복제본의 답을 기다리고, **복제본이 꺼져 있으면 저장이 멈춘다.**

```
alter system set synchronous_standby_names = '*';
select pg_reload_conf();
```

`-R`이 만든 연결의 이름은 `walreceiver`이고, `*`는 이름을 가리지 않는다.

**이어받기**

1. 원본의 마당과 PostgreSQL이 **정말 멈췄는지** 확인한다. 살아 있으면 멈추고, 다시 켜지지 않게 막는다. 네트워크만 끊긴 것이면 원본이 따로 계속 일한다. 마당은 이것을 알아낼 수 없다.
2. 예비 컴퓨터의 PostgreSQL을 원본으로 바꾼다. `t`가 나와야 한다.

   ```
   select pg_promote();
   ```

3. 동기 복제를 적어 두었으면 푼다. 이제 답할 복제본이 없어서 저장이 멈춘다.

   ```
   alter system reset synchronous_standby_names;
   select pg_reload_conf();
   ```

4. 예비 컴퓨터에서 `--check-data`를 한 번 하고 마당을 켠다. 모두 다시 로그인한다. 마지막 거래를 잃었을 수 있으므로 바깥 연결이 있으면 그 앞에 `--after-restore`를 돌린다(4절).
5. 마지막으로 저장한 것이 있는지 사람들과 확인한다.

옛 원본은 그대로 다시 켜지 않는다. 지우고 새 원본의 복제본으로 만든다.

## 6. SQL로 읽기

보고서 도구처럼 읽기만 하는 곳에는 `madang_read`의 뷰만 연다. 모델마다 뷰가 하나 있다(바깥 대화는 빼고).

```
create role reporting login;
\password reporting
grant connect on database madang to reporting;
```

나머지는 역할 `madang`으로 그 데이터베이스에서 한다.

```
grant usage on schema madang_read to reporting;
grant select on all tables in schema madang_read to reporting;
alter default privileges in schema madang_read grant select on tables to reporting;
```

마지막 줄이 있어야 모듈이 바뀌어 새로 만든 뷰도 읽을 수 있다.

```
select id, name, date, total from madang_read."sale.order" order by id desc limit 10;
```

- **마당의 권한은 여기에 적용되지 않는다.** 이 역할은 모든 회사의 원가, 사원 정보, 전표를 읽는다. 비밀번호와 토큰의 해시, 서명 열쇠가 든 설정의 값처럼 마당에서 아무도 볼 수 없는 필드와, 바깥 사람과 나눈 대화(`mail.message`)만 빠져 있다.
- 모델이 바뀌면 그 뷰를 지우고 새로 만든다. 그 위에 다른 뷰를 만들어 두었으면 마당이 시작하지 못한다. 따로 만들 것은 다른 데이터베이스에 둔다.
- 모듈을 바꾸는 동안에는 긴 조회와 `pg_dump`를 멈춘다. 표를 쥐고 있으면 모듈을 바꾸지 못하고 앞의 모습으로 돌아간다.

## 7. 끊겼을 때

- PostgreSQL이 멈추면 `/health`가 503을 답하고, 읽기와 저장이 모두 실패한다. 돌아오면 저절로 잇는다. 마당을 다시 켤 필요가 없다.
- `다른 프로그램이 PostgreSQL의 자료를 이어받았습니다`나 `PostgreSQL의 자료가 바뀌었습니다`를 적고 끝났으면, 다른 마당이 켜졌거나 누가 표를 고쳤다. 까닭을 찾은 뒤 다시 켠다.

| 시작할 때의 말 | 할 일 |
|---|---|
| `자료가 파일에 있습니다` | 옮기기를 하거나 `--database`를 뺀다 |
| `자료가 PostgreSQL에 있습니다` | `--database`를 적는다 |
| `다른 자료 폴더의 자료가 있습니다` | 폴더와 데이터베이스의 짝이 다르다. `--data`와 `--database`를 확인한다 |
| `데이터베이스에 마당의 자료가 없습니다` | 이름이나 포트가 틀렸다 |
| `chmod 600으로 막으십시오` | 비밀번호 파일을 다른 사용자도 읽을 수 있다 |

자료 폴더의 `postgres` 파일이 짝을 기억한다. 손으로 고치거나 지우지 않는다.

## 다른 컴퓨터의 PostgreSQL

터널을 띄워 두고 그 포트로 연결한다. 터널이 끊기면 서버가 멈춘 것과 같다. 서비스 관리자로 늘 켜 둔다.

```
ssh -N -L 127.0.0.1:6432:127.0.0.1:5432 계정@데이터베이스-서버
madang --data ~/madang-data --database postgres://madang@127.0.0.1:6432/madang --database-password-file …
```
