;; A server part put together by hand. An author's tools put a function of their
;; own before many functions of the host, and wasmtime looks at the time where
;; that begins. This one has none: its code calls the host straight, many times
;; in a row. `straight.rs` puts in what stands in braces.
(component
  ;; What the export is made of.
  (import "parties:plugin/types@1.0.0" (instance $types
    (type $m (record (field "id" u64) (field "name" string)))
    (export "member" (type (eq $m)))))
  (alias export $types "member" (type $member))
  (import "parties:plugin/events@1.0.0" (instance $events
    (alias outer 1 $member (type $member))
    (type $a (record (field "id" u64) (field "channel" u64) (field "started-by" u64) (field "resumed" bool)))
    (export "activity" (type $activity (eq $a)))
    (type $v (record (field "id" u64) (field "activity" u64) (field "member" $member) (field "language" string)))
    (export "view" (type $view (eq $v)))
    (type $vm (record (field "view" u64) (field "activity" u64) (field "member" u64) (field "data" (list u8))))
    (export "view-message" (type $view-message (eq $vm)))
    (type $p (record (field "channel" u64) (field "member" $member)))
    (export "presence" (type $presence (eq $p)))
    (type $r (enum "finished" "stopped" "cut-off"))
    (export "end-reason" (type $end-reason (eq $r)))
    (type $s (record (field "activity" u64) (field "sound" u64) (field "reason" $end-reason)))
    (export "sound-end" (type $sound-end (eq $s)))
    (type $c (record (field "id" u64) (field "channel" u64) (field "room" (option u64)) (field "activity" (option u64))
      (field "member" $member) (field "name" string) (field "arguments" string)))
    (export "command" (type $command (eq $c)))
    (type $cm (record (field "id" u64) (field "channel" u64) (field "author" $member) (field "text" string)))
    (export "chat-message" (type $chat-message (eq $cm)))
    (type $e (variant
      (case "configured") (case "activity-started" $activity) (case "activity-ended" u64) (case "view-opened" $view)
      (case "view-closed" u64) (case "view-message" $view-message) (case "voice-joined" $presence)
      (case "voice-left" $presence) (case "sound-ended" $sound-end) (case "command" $command)
      (case "chat-message" $chat-message) (case "stopping")))
    (export "event" (type (eq $e)))))
  (alias export $events "event" (type $event))

  ;; Ours.
  (import "parties:plugin/time@1.0.0" (instance $time (export "now" (func (result u64)))))
  (import "parties:plugin/views@1.0.0" (instance $views
    (type $e (enum "closed" "too-long")) (export "send-error" (type $error (eq $e)))
    (export "send" (func (param "view" u64) (param "data" (list u8)) (result (result (error $error)))))))
  (import "parties:plugin/chat@1.0.0" (instance $chat
    (type $e (enum "no-such-channel" "invalid" "too-many")) (export "post-error" (type $error (eq $e)))
    (export "post" (func async (param "channel" u64) (param "text" string) (result (result u64 (error $error)))))))
  (import "parties:plugin/voice@1.0.0" (instance $voice
    (type $h (record (field "member" u64) (field "at-ms" u64) (field "samples" (list u8))))
    (export "heard" (type $heard (eq $h)))
    (type $all (stream $heard))
    (type $e (enum "no-such-activity" "not-voice" "not-allowed")) (export "listen-error" (type $error (eq $e)))
    (export "listen" (func (param "activity" u64) (result (result $all (error $error)))))))

  ;; WASI 0.2.
  (import "wasi:clocks/monotonic-clock@0.2.0" (instance $clock2 (export "now" (func (result u64)))))
  (import "wasi:io/error@0.2.0" (instance $io-error (export "error" (type (sub resource)))))
  (alias export $io-error "error" (type $io-err))
  (import "wasi:io/streams@0.2.0" (instance $streams
    (alias outer 1 $io-err (type $e)) (export "error" (type $error (eq $e)))
    (type $s (variant (case "last-operation-failed" (own $error)) (case "closed")))
    (export "stream-error" (type $stream-error (eq $s)))
    (export "output-stream" (type $output (sub resource)))
    (export "[method]output-stream.write"
      (func (param "self" (borrow $output)) (param "contents" (list u8)) (result (result (error $stream-error)))))))
  (alias export $streams "output-stream" (type $output))
  (import "wasi:cli/stdout@0.2.0" (instance $stdout
    (alias outer 1 $output (type $o)) (export "output-stream" (type $output (eq $o)))
    (export "get-stdout" (func (result (own $output))))))
  (import "wasi:filesystem/types@0.2.0" (instance $files2
    (export "descriptor" (type $descriptor (sub resource)))
    (export "[method]descriptor.is-same-object"
      (func (param "self" (borrow $descriptor)) (param "other" (borrow $descriptor)) (result bool)))))
  (alias export $files2 "descriptor" (type $descriptor2))
  (import "wasi:filesystem/preopens@0.2.0" (instance $preopens2
    (alias outer 1 $descriptor2 (type $d)) (export "descriptor" (type $descriptor (eq $d)))
    (export "get-directories" (func (result (list (tuple (own $descriptor) string)))))))
  (import "wasi:sockets/network@0.2.0" (instance $network2 (export "network" (type (sub resource)))))
  (alias export $network2 "network" (type $network))
  (import "wasi:sockets/instance-network@0.2.0" (instance $instance-network
    (alias outer 1 $network (type $n)) (export "network" (type $network (eq $n)))
    (export "instance-network" (func (result (own $network))))))

  ;; WASI 0.3.
  (import "wasi:clocks/monotonic-clock@0.3.0" (instance $clock3
    (export "now" (func (result u64)))
    (export "wait-for" (func async (param "how-long" u64)))))
  (import "wasi:filesystem/types@0.3.0" (instance $files3
    (export "descriptor" (type $descriptor (sub resource)))
    (export "[method]descriptor.is-same-object"
      (func async (param "self" (borrow $descriptor)) (param "other" (borrow $descriptor)) (result bool)))))
  (alias export $files3 "descriptor" (type $descriptor3))
  (import "wasi:filesystem/preopens@0.3.0" (instance $preopens3
    (alias outer 1 $descriptor3 (type $d)) (export "descriptor" (type $descriptor (eq $d)))
    (export "get-directories" (func (result (list (tuple (own $descriptor) string)))))))
  (import "wasi:sockets/types@0.3.0" (instance $sockets3
    (type $e (variant (case "access-denied") (case "not-supported") (case "invalid-argument") (case "out-of-memory")
      (case "timeout") (case "invalid-state") (case "address-not-bindable") (case "address-in-use")
      (case "remote-unreachable") (case "connection-refused") (case "connection-broken") (case "connection-reset")
      (case "connection-aborted") (case "datagram-too-large") (case "other" (option string))))
    (export "error-code" (type $error (eq $e)))
    (type $f (enum "ipv4" "ipv6")) (export "ip-address-family" (type $family (eq $f)))
    (export "tcp-socket" (type $socket (sub resource)))
    (export "[static]tcp-socket.create"
      (func (param "address-family" $family) (result (result (own $socket) (error $error)))))
    (export "[method]tcp-socket.get-is-listening" (func (param "self" (borrow $socket)) (result bool)))))
  (import "wasi:http/types@0.3.0" (instance $http
    (export "fields" (type $fields (sub resource)))
    (export "[constructor]fields" (func (result (own $fields))))
    (export "[method]fields.has" (func (param "self" (borrow $fields)) (param "name" string) (result bool)))))
  (alias export $http "fields" (type $fields))

  (core module $page
    (memory (export "memory") 33)
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      ;; A place for each length: a text does not lie on the list it is in.
      (i32.add (i32.const 1024) (i32.mul (local.get 3) (i32.const 64)))))
  (core instance $page (instantiate $page))
  (alias core export $page "memory" (core memory $memory))
  (alias core export $page "realloc" (core func $realloc))

  (core func $now (canon lower (func $time "now")))
  (core func $send (canon lower (func $views "send") (memory $memory)))
  (core func $post (canon lower (func $chat "post") (memory $memory)))
  (core func $post-async (canon lower (func $chat "post") (memory $memory) async))
  (core func $listen (canon lower (func $voice "listen") (memory $memory)))
  (core func $clock2 (canon lower (func $clock2 "now")))
  (core func $stdout (canon lower (func $stdout "get-stdout")))
  (core func $write (canon lower (func $streams "[method]output-stream.write") (memory $memory)))
  (core func $folders2 (canon lower (func $preopens2 "get-directories") (memory $memory) (realloc $realloc)))
  (core func $same2 (canon lower (func $files2 "[method]descriptor.is-same-object")))
  (core func $network (canon lower (func $instance-network "instance-network")))
  (core func $network-drop (canon resource.drop $network))
  (core func $clock3 (canon lower (func $clock3 "now")))
  (core func $wait-for (canon lower (func $clock3 "wait-for")))
  (core func $folders3 (canon lower (func $preopens3 "get-directories") (memory $memory) (realloc $realloc)))
  (core func $same3 (canon lower (func $files3 "[method]descriptor.is-same-object")))
  (core func $socket (canon lower (func $sockets3 "[static]tcp-socket.create") (memory $memory) (realloc $realloc)))
  (core func $listening (canon lower (func $sockets3 "[method]tcp-socket.get-is-listening")))
  (core func $fields (canon lower (func $http "[constructor]fields")))
  (core func $has (canon lower (func $http "[method]fields.has") (memory $memory)))
  (core func $fields-drop (canon resource.drop $fields))

  (type $bytes (stream u8))
  (core func $pipe (canon stream.new $bytes))
  (core func $pipe-write (canon stream.write $bytes async (memory $memory)))
  (core func $pipe-read (canon stream.read $bytes async (memory $memory)))
  (core func $pipe-cancel (canon stream.cancel-write $bytes))
  (core func $set (canon waitable-set.new))
  (core func $set-drop (canon waitable-set.drop))
  (core func $join (canon waitable.join))
  (type $all-events (stream $event))
  (core func $event (canon stream.read $all-events async (memory $memory) (realloc $realloc)))
  (type $gives (result (error string)))
  (core func $return (canon task.return (result $gives) (memory $memory)))

  (core module $code
    (import "page" "memory" (memory 33))
{IMPORTS}
    (func $all (local $one i32) (local $two i32) (local $both i64)
      (call $say (i64.const 1))
      {READY}
      {CALLS}
      (call $say (i64.const 2)))
    ;; Posts something into this channel.
    (func $say (param $channel i64)
      (drop (call $post-async (local.get $channel) (i32.const 0) (i32.const 1) (i32.const 8))))
    (func $end (result i32) (call $return (i32.const 0) (i32.const 0) (i32.const 0)) (i32.const 0))
    ;; Asks for an event. The answer 2 is "wake me", with the set to wait for
    ;; above it, and 1 is "go on".
    (func $wait (param $events i32) (result i32) (local $set i32)
      (local.set $set (call $set))
      (call $join (local.get $events) (local.get $set))
      (if (result i32) (i32.eq (call $event (local.get $events) (i32.const 0) (i32.const 1)) (i32.const -1))
        (then (i32.or (i32.shl (local.get $set) (i32.const 4)) (i32.const 2)))
        (else (i32.const 1))))
    (func (export "run") (param $events i32) (result i32)
      {RUN})
    (func (export "hears") (param i32 i32 i32) (result i32)
      {HEARS})
    {START})
  (core instance $code (instantiate $code
    (with "page" (instance $page))
    (with "host" (instance
{EXPORTS}
    ))))
  (alias core export $code "hears" (core func $hears))
  (func (export "run") async (param "events" $all-events) (result $gives)
    (canon lift (core func $code "run") async (memory $memory) (realloc $realloc) (callback $hears))))
