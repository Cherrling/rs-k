.. SPDX-License-Identifier: GPL-2.0

Wave 7 native IPv6 route lookup state
=====================================

Scope
-----

This package moves IPv6 route allocation, FIB lookup callbacks, cached and
per-CPU route selection, input next-header flow setup, output policy
selection, PMTU exception decisions, and redirect entry handling into Rust.
``CONFIG_RUST_IPV6_ROUTE_LOOKUP_STATE`` depends on ``IPV6`` and ``RUST``.
It is enabled by default when those dependencies exist. Disabling the option
restores complete C implementations. C-only builds disable every Rust
migration option.

Rust directly defines these thirteen production entries:

* ``ip6_dst_alloc()``
* ``rt6_lookup()``
* ``ip6_route_lookup()``
* ``ip6_pol_route()``
* ``ip6_route_input_lookup()``
* ``ip6_route_input()``
* ``ip6_route_output_flags()``
* ``ip6_update_pmtu()``
* ``ip6_redirect()``
* ``ip6_pol_route_lookup()``
* ``ip6_pol_route_input()``
* ``ip6_pol_route_output()``
* ``__ip6_rt_update_pmtu()``

``ip6_dst_alloc()`` and ``rt6_lookup()`` keep their ordinary exports.
``ip6_route_lookup()``, ``ip6_pol_route()``, ``ip6_route_input_lookup()``,
``ip6_route_input()``, ``ip6_route_output_flags()``, ``ip6_update_pmtu()``,
and ``ip6_redirect()`` keep their GPL-only exports. The four route callback
and internal PMTU entries remain unexported.

Rust owns allocation state, FIB node and leaf interpretation, callback
dispatch, cached and per-CPU route selection, reference acquisition, input
flow construction, output policy selection, PMTU exception decisions, and
redirect flow handling.

Call composition
----------------

Production IPv6 route, input, output, PMTU, and redirect paths call the
thirteen direct Rust entries.
``ip6_route_input()`` calls the direct Rust input lookup entry, which enters
the retained rule helper and calls the direct Rust input callback.
``ip6_route_output_flags()`` enters the retained output rule helper and calls
the direct Rust output callback.
Both callbacks delegate route selection to the direct Rust route-policy
entry.

``ip6_route_lookup()`` and ``rt6_lookup()`` enter the retained rule helper
and call the direct Rust lookup callback.
``ip6_update_pmtu()`` and ``ip6_redirect()`` call the direct Rust output and
redirect lookup entries before completing the retained PMTU or redirect
operation.

Every Rust entry calls C only through narrow helpers. Fallback, non-direct
KASAN, and C-only paths call complete C implementations of all thirteen
entries. Those implementations retain the original policy, RCU, per-CPU,
reference, and completion order.

Retained helpers
----------------

The package adds 72 unexported helpers under the
``rust_helper_ipv6_route_`` prefix in ``net/ipv6/route.c``.

Twenty helpers retain RCU, references, allocation, null-route access, and
synchronization:

* ``rcu_read_lock()`` and ``rcu_read_unlock()`` retain RCU entry and exit.
* ``dst_hold_safe()``, ``dst_hold()``, ``dst_release()``,
  ``dst_release_immediate()``, and ``dst_use_noref()`` retain destination
  references and use time.
* ``jiffies()`` retains the destination use timestamp source.
* ``dst_alloc()``, ``rt6_info_init()``, and ``rt6_stat_alloc()`` retain
  allocation and route initialization.
* ``rt6_null()``, ``fib6_null()``, and ``dev_net()`` retain namespace
  fallback and device namespace access.
* ``dst_to_rt6()``, ``dst_is_uncached()``, ``validate_pol_noref()``, and
  ``net_forwarding()`` retain destination conversion and policy
  observation.
* ``local_bh_disable()`` and ``local_bh_enable()`` retain per-CPU route
  protection.

Twenty-four helpers retain FIB resolution, rule dispatch, cached and per-CPU
route state:

* ``fib6_node_lookup()``, ``fib6_node_leaf()``, ``fib6_backtrack()``, and
  ``fib6_device_match()`` retain FIB node traversal and device admission.
* ``fib6_select_path()`` and ``fib6_table_lookup()`` retain path and table
  resolution.
* ``fib6_rule_lookup_lookup()``, ``fib6_rule_lookup_input()``, and
  ``fib6_rule_lookup_output()`` retain policy-rule dispatch to direct Rust
  callbacks.
* ``fib6_find_cached_rt()``, ``rt6_copy_init()``, ``rt6_cache_alloc()``,
  ``rt6_uncached_add()``, ``rt6_get_pcpu_route()``, and
  ``rt6_make_pcpu_route()`` retain exception and per-CPU route operations.
* ``fib6_info_hold_safe()``, ``fib6_info_release()``,
  ``fib6_info_dst_flags()``, ``fib6_info_nh()``, ``fib6_nh_dev()``,
  ``fib6_nh_gw_family()``, ``fib6_nh_ifindex()``, and
  ``rt6_from_rcu()`` retain FIB and nexthop field access.
* ``trace_fib6_table_lookup()`` retains the existing FIB tracepoint.

Nineteen helpers retain input, output, socket, packet, tunnel, and
multipath-flow access:

* ``rt6_need_strict()``, ``ipv6_addr_type()``, ``ipv6_addr_any()``, and
  ``l3mdev_link_scope()`` retain address and link-scope policy.
* ``sk_bound_dev_if()`` and ``sk_srcprefs()`` retain optional socket policy.
* ``net_fwmark_reflect()`` retains PMTU mark policy.
* ``skb_ipv6_header()``, ``skb_dev()``, ``skb_dev_net()``, ``skb_mark()``,
  ``skb_tunnel_info()``, ``skb_tunnel_mode()``,
  ``skb_tunnel_tun_id()``, ``fib6_rules_early_flow_dissect()``,
  ``rt6_multipath_hash()``, ``skb_dst_drop()``,
  ``skb_dst_set_noref()``, and ``ip6_flowinfo()`` retain packet, tunnel,
  dissector, hash, and destination attachment operations.

Nine helpers retain PMTU exceptions and redirect execution:

* ``dst6_mtu()`` and ``dst_confirm_neigh()`` retain current MTU and
  neighbour confirmation.
* ``sk_pmtu_addresses()`` retains socket PMTU key addresses.
* ``nexthop_fib6_nh_match()`` retains multipath nexthop matching.
* ``rt6_do_update_pmtu()``, ``rt6_update_exception_stamp()``, and
  ``rt6_insert_exception()`` retain PMTU and exception updates.
* ``route_redirect_lookup()`` and ``rt6_do_redirect()`` retain redirect
  route dispatch and installation.

Rust owns every branch, validation, admission, cache decision, reference
pairing, rollback, and completion choice.
C retains route, destination, flow, FIB, nexthop, device, socket, tunnel,
packet, and IPv6-header layouts. C also retains FIB tables and programming,
locks and RCU, references, allocation, packet parsing, neighbour and
redirect primitives, and complete fallback implementations.

Rust ownership
--------------

Allocation and FIB callbacks
----------------------------

``ip6_dst_alloc()`` calls C only to allocate the destination. Rust
initializes the route body and increments route allocation statistics.
The ordinary export and null-return behavior stay unchanged.

``ip6_pol_route_lookup()`` enters RCU, reads a FIB node leaf, applies device
matching, and follows backtracks until it selects a live result or the
permanent null route. Rust owns reject-route construction, cached exception
selection, safe reference acquisition, destination use updates, and route
creation. A failed FIB reference or route allocation falls back to the
namespace null route with its own reference.
The FIB tracepoint runs before Rust exits RCU.

``ip6_route_lookup()`` and ``rt6_lookup()`` dispatch through the retained
policy-rule helper to the direct Rust callback. ``rt6_lookup()`` constructs
the flow, applies strict and source-address flags, checks the returned
destination error, releases a failed destination, and returns only a
successful route.

General route policy and input
------------------------------

``ip6_pol_route()`` validates no-reference RCU use, derives strict lookup
flags, enters RCU, and calls the retained FIB table lookup. Rust owns
null-result handling, output-interface matching, path selection, cache
selection, known-nexthop uncached clone creation, per-CPU route lookup and
creation, and final reference acquisition.

``ip6_pol_route_input()`` and ``ip6_pol_route_output()`` call the direct Rust
route-policy entry with the flow input and output interface indexes.
``ip6_route_input_lookup()`` applies strict interface policy for selected
addresses and dispatches through the retained input-rule helper.

``ip6_route_input()`` builds the IPv6 flow from packet addresses, flow
label, mark, protocol, input interface, and tunnel ID. For a receive tunnel,
the tunnel ID is supplied only outside transmit mode. Rust owns early flow
dissection, ICMPv6 multipath hashing, destination replacement, and
no-reference route attachment.

Output lookup and reference transfer
------------------------------------

``ip6_route_output_flags()`` enters RCU and selects an output route without a
reference. Multicast and link-local destinations first use the L3-master
link-scope helper. Rust sets the input interface to loopback, applies
no-reference, interface, source-address, and source-preference flags, and
dispatches through the retained output-rule helper.

Rust leaves an uncached destination reference untouched. For every other
destination, Rust attempts a safe reference. If acquisition fails, Rust
selects the permanent namespace null route and takes its reference before
leaving RCU.

PMTU and redirect handling
--------------------------

``__ip6_rt_update_pmtu()`` derives destination and source addresses from a
packet header or socket, confirms the neighbour when requested, and rejects
MTUs below the IPv6 minimum or at or above the current route MTU. Rust owns
cache eligibility, direct route metric update, exception stamp updates,
FIB reference acquisition, multipath nexthop matching, exception clone
creation, PMTU update, insertion, rollback, and RCU exit.

``ip6_update_pmtu()`` builds the flow, reflects the packet mark only when
configured, resolves the direct Rust output route, calls the direct Rust
PMTU entry, and releases the destination.
``ip6_redirect()`` builds the loopback-input flow, dispatches the redirect
through the retained redirect-rule helper, installs the redirect, and
releases the destination. Both entries complete whether route lookup
succeeds or fails.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all thirteen selected entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN retain
the Rust object but define no package entry, helper, or test control there.
All entries keep their original export class. Every helper and test control
remains unexported.

KUnit, failure, and isolation
-----------------------------

The package adds four common KUnit cases in
``lib/tests/ipv6_route_lookup_state_kunit.c``. They run with the native Rust
implementation and every complete C implementation:

* Route allocation verifies normal and no-account destination flags,
  initialized route fields, null source, gateway, and error state.
* A temporary ``/128`` route verifies real route lookup, address lookup,
  output lookup, and direct route-policy selection.
* Input and exception entry calls verify PMTU update, redirect, and packet
  route attachment on a live loopback route.
* Four coordinated workers perform 128 output-lookup and allocation/release
  rounds each.

The two native-only cases cover:

* Fourteen injected entry and stage failures across all thirteen entries,
  exact consumed-failure counting, and successful recovery on following
  calls.
* Rust stage-completion counters and ordered trace records for allocation
  and output route selection.

Rust adds eight focused KUnit controls with the prefix
``rust_ipv6_route_lookup_test_``:

* ``reset()``, ``scope()``, and ``capture()`` select isolated observation.
* ``fail_next()`` injects one entry and stage failure.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report failure, stage, and trace results.

These controls live outside the 72 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/ipv6_route_lookup_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Focused, adjacent, and startup evidence
---------------------------------------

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

An adjacent Native tree enables IPv4 route lookup, IPv6 route lookup, route
and neighbour state, route-neighbour lifecycle, and IPv6 transport tests.
At SMP4, the five suites pass 30 cases without a skip or diagnostic.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

Build, frame, object, and export evidence
-----------------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
Their build logs report no compiler warning or error.
The final Native, fallback, C-only, KCSAN, PREEMPT_RT, Production, and three
isolated KUnit images use image number 3.
KASAN and KASAN Native use image number 4 after their export-target
generation.

KASAN and KASAN Native rebuild their package Rust, route, and present KUnit
objects with a 2048-byte warning threshold.
Both builds report no compiler diagnostic.
Every rebuilt object matches its final 4096-byte object byte for byte.
The restored objects match their saved final objects, and focused and
startup checks repeat successfully.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all thirteen direct entries.
Their C objects define none of the entries and retain exactly 72 package
helpers in ``net/ipv6/route.o``.
Fallback, non-direct KASAN, and C-only C objects retain all thirteen complete
implementations and define no package helper.
C-only has no Rust migration object.

The final object audit covers eight classes and 104 entry instances with no
failure.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 1766, 1233, 1256, 3339, 2756, 1766, 1766, and 826
instructions across their thirteen entry bodies.
The combined disassembled total is 14708 instructions.
Every entry body is non-empty.

The KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/ipv6_route_lookup_state_kunit.o`` object only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``Module.symvers`` preserves the two ordinary exports and seven
GPL-only exports.
The four internal entries, all 72 helpers, and all eight controls receive no
export.

Four external-module probes ran against the final Production tree and
returned status 2.
The GPL probe resolved the two ordinary and seven GPL-only exports and
failed only for the four unexported entries.
The proprietary probe resolved the two ordinary exports, rejected the seven
GPL-only exports, and failed for the four unexported entries.
The helper probe failed for all 72 helpers: modpost emitted ten unresolved
symbol errors and suppressed 62 more warnings.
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

An allocation or FIB callback defect can read the wrong leaf, skip a
backtrack, create a reject route incorrectly, omit a reference, update use
time after RCU exit, or leak an interrupt-disabled per-CPU section.

A route-policy or input defect can use the wrong strict flags, select a
wrong cache, skip an uncached known-nexthop clone, attach a packet without
the retained flag state, or drop or replace a destination too early.

A lookup or output defect can apply source and interface policy out of
order, enter RCU too late, leave a no-reference rule violation, or fail to
take the namespace null route when reference acquisition fails.

A PMTU or redirect defect can use the wrong address tuple or mark, ignore
the IPv6 minimum or current MTU, enter RCU late, match the wrong multipath
nexthop, change expiry, or release a destination before completion.

A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, remove a complete fallback, or move route policy
into C.
