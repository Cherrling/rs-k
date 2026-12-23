.. SPDX-License-Identifier: GPL-2.0

Wave 7 native IPv4 route lookup state
=====================================

Scope
-----

This package moves IPv4 output route lookup, route allocation, cache
selection, flow handoff, PMTU exception decisions, and redirect entry state
into Rust. ``CONFIG_RUST_IPV4_ROUTE_LOOKUP_STATE`` depends on ``INET`` and
``RUST``. It is enabled by default when those dependencies exist. Disabling
the option restores complete C implementations. C-only builds disable every
Rust migration option.

Rust directly defines these eight production entries:

* ``rt_dst_alloc()``
* ``__mkroute_output()``
* ``ip_route_output_key_hash_rcu()``
* ``ip_route_output_key_hash()``
* ``ip_route_output_flow()``
* ``__ip_rt_update_pmtu()``
* ``ipv4_update_pmtu()``
* ``ipv4_redirect()``

``rt_dst_alloc()`` keeps its ordinary export. ``ip_route_output_key_hash()``,
``ip_route_output_flow()``, ``ipv4_update_pmtu()``, and ``ipv4_redirect()``
keep their GPL-only exports. The other three entries remain unexported.

Rust owns output flow validation, source and output-device selection, FIB
result interpretation, cache validity and reference acquisition, route
construction decisions, XFRM handoff, PMTU exception decisions, and redirect
entry handling.

Call composition
----------------

Production IPv4 output paths call the eight direct Rust entries.
``ip_route_output_key_hash()`` owns its RCU read section and stack-local FIB
result. It calls the Rust ``ip_route_output_key_hash_rcu()`` resolver.
``ip_route_output_flow()`` calls the retained Rust route-lookup entry and
transfers its route reference to XFRM.
``ipv4_update_pmtu()`` and ``ipv4_redirect()`` also call retained Rust
lookup and update entries.

Every Rust entry calls C only through narrow helpers. The fallback and C-only
paths call complete C implementations of all eight entries. The complete C
implementations retain their original policy and reference order.

Retained helpers
----------------

The package adds 55 unexported helpers under the
``rust_helper_ipv4_route_`` prefix in ``net/ipv4/route.c``.

Ten helpers retain RCU, error-pointer, route-reference, clock, cache, and
generation operations:

* ``rcu_read_lock()`` and ``rcu_read_unlock()`` retain RCU entry and exit.
* ``error()`` and ``is_error()`` retain the C error-pointer representation.
* ``put()`` and ``dst_hold_safe()`` retain route release and cache-reference
  acquisition.
* ``jiffies()`` and ``time_before()`` retain PMTU expiry clock operations.
* ``rt_genid()`` and ``current_genid()`` retain device and route generation
  observation.

Sixteen helpers retain allocation, field setup, address and device policy,
and device selection:

* ``dst_alloc()`` retains route-object allocation and destination
  initialization.
* ``rt_clear_pmtu()``, ``set_default_output()``, ``set_local_input()``,
  ``set_multicast_output()``, and ``set_mroute_callbacks()`` retain route
  field and callback publication.
* ``addr_class()``, ``dev_class()``, ``in_dev_class()``,
  ``in_dev_get_rcu()``, ``ip_check_mc_rcu()``, and
  ``l3mdev_master_dev_rcu()`` retain policy and multicast classification.
* ``loopback_dev()``, ``dev_by_index_rcu()``, ``ip_dev_find()``, and
  ``inet_select_addr()`` retain device and source-address lookup.

Thirteen helpers retain FIB programming and exception access:

* ``fib_lookup()`` and ``fib_select_path()`` retain FIB resolution and path
  selection.
* ``fib_result_dev()``, ``fib_result_oif()``, ``fib_result_nhc()``,
  ``fib_result_prefsrc()``, ``fib_info_num_path()``, ``fib_info_nhc()``, and
  ``nhc_gateway_link()`` retain result and nexthop field access.
* ``find_exception()``, ``exception_output_rt()``,
  ``nhc_pcpu_output_rt()``, and ``dst_obsolete_read()`` retain exception
  lookup, cached-route retrieval, and cache-state observation.

Sixteen helpers retain route construction, PMTU, XFRM, and redirect
operations:

* ``rt_set_nexthop()``, ``lwtunnel_set_redirect()``, and
  ``stat_increment()`` retain nexthop publication, redirect setup, and route
  statistics.
* ``net_min_pmtu()``, ``net_mtu_expires()``, ``dst_dev_net_rcu()``,
  ``ip_mtu_locked()``, ``ipv4_mtu()``, ``rt_pmtu()``,
  ``dst_expires_read()``, and ``update_or_create_fnhe()`` retain PMTU
  policy values, field observation, and exception programming.
* ``build_pmtu_flow()``, ``build_redirect_flow()``, ``do_redirect()``,
  ``xfrm_lookup_route()``, and ``dst_to_rtable()`` retain packet parsing,
  redirect execution, XFRM lookup, and destination conversion.

Rust owns every branch, validation, admission, cache decision, reference
pairing, rollback, and completion choice.
C retains route, destination, flow, FIB, nexthop, device, socket, and packet
layouts. C also retains FIB programming, locks and RCU, references, clocks,
route allocation, field publication, route statistics, neighbour and
redirect policy, XFRM lookup, and packet parsing.

Rust ownership
--------------

Route allocation and construction
---------------------------------

``rt_dst_alloc()`` calls C only to allocate and initialize the destination.
Rust records the device generation, publishes the requested flags and route
type, clears input and gateway state, clears PMTU state, and selects the
default output callback. For a local route, Rust also selects the local-input
callback. Rust releases an allocated route when a later construction stage
fails.

``__mkroute_output()`` checks the output device and address policy.
It normalizes broadcast, multicast, local, and zero-net route types and
flags. Rust selects the cache policy, inspects the matching exception or
per-CPU cache, and acquires a valid cached reference when one exists.
For a new route, Rust owns allocation failure handling, cache statistics,
multicast and multicast-forwarding callbacks, nexthop publication,
lwtunnel redirect setup, and completion.

Lookup and flow resolution
--------------------------

``ip_route_output_key_hash_rcu()`` validates the output interface and selects
the source and output device. It resolves source-address, loopback, L3-master,
FIB, and route-type cases in their original order. Rust calls the retained
FIB lookup and path selector, interprets the result, and selects the final
route construction path.

``ip_route_output_key_hash()`` sets the flow input interface to the loopback
index, constructs the stack-local FIB result, enters RCU, calls the direct
RCU resolver, and exits RCU.

``ip_route_output_flow()`` acquires an output route through the direct lookup
entry. For a nonzero protocol, Rust publishes the route output interface to
the flow, hands the destination reference to XFRM, and converts the XFRM
destination back to the route or error-pointer representation.

PMTU and redirect handling
--------------------------

``__ip_rt_update_pmtu()`` exits when the destination MTU is locked or the
reported MTU is smaller than the current MTU. Rust enters RCU, reads the
network minimum and expiry policy, clamps the MTU when required, tests the
existing exception state, performs FIB lookup and path selection, and
updates every multipath nexthop exception in order.

``ipv4_update_pmtu()`` builds the flow, resolves the route, calls the direct
PMTU update entry, and releases the route reference.
``ipv4_redirect()`` builds the flow, resolves the route, calls the retained
redirect operation, and releases the route reference.
Both entries complete whether the route lookup succeeds or fails.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all eight selected entries.
The 55 helpers are absent from those C objects.
C-only has no Rust migration object.
Fallback and non-direct KASAN retain the Rust object but define no package
entry, helper, or test control there.
All entries keep their original export class. Every helper and test control
remains unexported.

KUnit, failure, and isolation
-----------------------------

The package adds four common KUnit cases in
``lib/tests/ipv4_route_lookup_state_kunit.c``.
They run with the Rust implementation and every complete C implementation:

* Direct route allocation verifies generation, type, flags, PMTU, and
  callback state.
* Output lookup covers the zero-address local path, an invalid multicast
  source, and an unknown output interface.
* Flow lookup and exception entry calls cover route output-interface
  publication, PMTU update, and redirect.
* Four coordinated workers perform 64 route allocation and release cycles
  each.

The two native-only cases cover:

* Eight entry failure points with eight consumed failures and full recovery on
  the following call.
* Rust stage counters and operation trace order for allocation, RCU lookup,
  route construction, flow output-interface publication, and XFRM handoff.

Rust adds eight focused KUnit controls with the prefix
``rust_ipv4_route_lookup_test_``:

* ``reset()``, ``scope()``, and ``capture()`` select isolated observation.
* ``fail_next()`` injects one entry and stage failure.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report failure, stage, and trace results.

These controls live outside the 55 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/ipv4_route_lookup_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Focused and startup evidence
----------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the six-case
suite at SMP1 and SMP4.
The SMP1 starts pass five cases and skip the concurrency case.
The SMP4 starts pass all six cases.
KCSAN runs with ``nohz=off``.
Every selected case reports no runtime diagnostic.

Temporary fallback, C-only, and non-direct KASAN test configurations pass the
four common cases at SMP1 and SMP4.
The SMP1 starts pass three cases and skip the concurrency case.
The SMP4 starts pass all four cases.
The final fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
The final image numbers are Native 28, fallback 25, C-only 25, KASAN 28,
KASAN Native 26, KCSAN 27, PREEMPT_RT 26, and Production 20.

KASAN and KASAN Native rebuild two and three package Rust, route, and present
KUnit objects with a 2048-byte warning threshold.
Both builds report no diagnostic.
Every rebuilt object matches its final 4096-byte object byte for byte.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all eight direct entries.
Their C objects define none of the entries and retain exactly 55 package
helpers in ``net/ipv4/route.o``.
Fallback, non-direct KASAN, and C-only C objects retain all eight complete
implementations and define no package helper.
C-only has no Rust migration object.

The final object audit covers eight classes and 64 entry instances with no
failure.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 1546, 990, 990, 3467, 2827, 1546, 1546, and 845
instructions across their eight entry bodies.
The combined disassembled total is 13757 instructions.
Every entry body is non-empty.

The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/ipv4_route_lookup_state_kunit.o`` object only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``Module.symvers`` preserves the ordinary ``rt_dst_alloc()``
export and the four GPL-only exports.
The three internal entries, all 55 helpers, and all eight controls receive no
export.

Four external-module probes ran against the final Production tree and
returned status 2.
The GPL probe resolved the ordinary and GPL-only exports and failed only
for the three unexported entries.
The proprietary probe resolved the ordinary export, rejected the four
GPL-only exports, and failed for the three unexported entries.
The helper probe failed for all 55 helpers: modpost emitted ten
unresolved-symbol errors and suppressed 45 more warnings.
The control probe failed for all eight controls.

Static validation evidence
--------------------------

The package Rust source passes direct Rustfmt.
Direct clang-format passes the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native and Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict patch and commit checkpatch report no errors or warnings.

Risk
----

An allocation defect can publish the wrong generation, flag, type, PMTU, or
callback state or leak the route after a failure.

A route-construction defect can select the wrong address policy, cache class,
nexthop exception, route flag, callback, or reference.

A lookup or flow defect can skip source or device validation, use the wrong
FIB result, enter RCU too late, hand the wrong output interface to XFRM, or
release a route while XFRM still owns the destination.

A PMTU or redirect defect can ignore a locked or smaller MTU, update outside
RCU, skip a multipath nexthop, change exception expiry, or release the route
before the operation completes.

A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, remove a complete fallback, or move a route policy
decision into C.
