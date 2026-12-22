// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/percpu.h>
#include <linux/percpu_counter.h>
#include <linux/refcount.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/socket-memory-state-rust.h>
#include <linux/types.h>
#include <net/proto_memory.h>
#include <net/sock.h>

#define SOCKET_MEMORY_TEST_WORKERS 4
#define SOCKET_MEMORY_TEST_ROUNDS 64
#define SOCKET_MEMORY_TEST_TIMEOUT (5 * HZ)

struct socket_memory_test_fixture {
	struct sock sk;
	struct proto prot;
	atomic_long_t allocated;
	struct percpu_counter sockets_allocated;
	int __percpu *per_cpu_fw_alloc;
	long sysctl_mem[3];
	int sysctl_wmem;
	int sysctl_rmem;
	unsigned long memory_pressure;
	bool counter_ready;
};

static atomic_t socket_memory_test_enter_calls;
static atomic_t socket_memory_test_leave_calls;

static void socket_memory_test_enter_pressure(struct sock *sk)
{
	(void)sk;
	atomic_inc(&socket_memory_test_enter_calls);
}

static void socket_memory_test_leave_pressure(struct sock *sk)
{
	(void)sk;
	atomic_inc(&socket_memory_test_leave_calls);
}

static void socket_memory_test_fixture_destroy(void *data)
{
	struct socket_memory_test_fixture *fixture = data;

	if (fixture->counter_ready)
		percpu_counter_destroy(&fixture->sockets_allocated);
	free_percpu(fixture->per_cpu_fw_alloc);
}

static void
socket_memory_test_fixture_reset(struct socket_memory_test_fixture *fixture);

static struct socket_memory_test_fixture *
socket_memory_test_fixture_new(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture;
	unsigned int cpu;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;

	fixture->per_cpu_fw_alloc = alloc_percpu_gfp(int, GFP_KERNEL);
	if (!fixture->per_cpu_fw_alloc)
		return NULL;

	for_each_possible_cpu(cpu) {
		int *fw = per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu);

		*fw = 0;
	}

	ret = percpu_counter_init(&fixture->sockets_allocated, 0, GFP_KERNEL);
	if (ret) {
		free_percpu(fixture->per_cpu_fw_alloc);
		return NULL;
	}
	fixture->counter_ready = true;

	fixture->prot.memory_allocated = &fixture->allocated;
	fixture->prot.per_cpu_fw_alloc = fixture->per_cpu_fw_alloc;
	fixture->prot.sockets_allocated = &fixture->sockets_allocated;
	fixture->prot.sysctl_mem = fixture->sysctl_mem;
	fixture->prot.sysctl_wmem = &fixture->sysctl_wmem;
	fixture->prot.sysctl_rmem = &fixture->sysctl_rmem;
	fixture->prot.memory_pressure = &fixture->memory_pressure;
	fixture->sk.sk_prot = &fixture->prot;

	/* clang-format off */
	ret = kunit_add_action_or_reset(test,
					socket_memory_test_fixture_destroy,
					fixture);
	/* clang-format on */
	if (ret)
		return NULL;

	socket_memory_test_fixture_reset(fixture);
	return fixture;
}

static void
socket_memory_test_fixture_reset(struct socket_memory_test_fixture *fixture)
{
	unsigned int cpu;

	atomic_long_set(&fixture->allocated, 0);
	percpu_counter_set(&fixture->sockets_allocated, 0);
	for_each_possible_cpu(cpu) {
		int *fw = per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu);

		*fw = 0;
	}

	fixture->sysctl_mem[0] = 1024;
	fixture->sysctl_mem[1] = 2048;
	fixture->sysctl_mem[2] = 4096;
	fixture->sysctl_wmem = 1024;
	fixture->sysctl_rmem = 1024;
	fixture->memory_pressure = 0;

	fixture->prot.enter_memory_pressure = NULL;
	fixture->prot.leave_memory_pressure = NULL;
	fixture->prot.memory_pressure = &fixture->memory_pressure;
	fixture->prot.sysctl_wmem_offset = 0;
	fixture->prot.sysctl_rmem_offset = 0;

	fixture->sk.sk_bypass_prot_mem = false;
	fixture->sk.sk_type = SOCK_DGRAM;
	atomic_set(&fixture->sk.sk_rmem_alloc, 0);
	fixture->sk.sk_wmem_queued = 0;
	refcount_set(&fixture->sk.sk_wmem_alloc, 1);
	fixture->sk.sk_forward_alloc = 0;
	fixture->sk.sk_sndbuf = 65536;
	fixture->sk.sk_reserved_mem = 0;
	fixture->sk.sk_userlocks = 0;

	atomic_set(&socket_memory_test_enter_calls, 0);
	atomic_set(&socket_memory_test_leave_calls, 0);
}

static void
socket_memory_test_fixture_limits(struct socket_memory_test_fixture *fixture,
				  long soft, long pressure, long hard)
{
	fixture->sysctl_mem[0] = soft;
	fixture->sysctl_mem[1] = pressure;
	fixture->sysctl_mem[2] = hard;
}

/* clang-format off */
static void
socket_memory_test_fixture_clear_percpu(struct socket_memory_test_fixture *fixture)
{
	unsigned int cpu;

	for_each_possible_cpu(cpu) {
		int *fw = per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu);

		*fw = 0;
	}
}

static int
socket_memory_test_fixture_percpu_sum(const struct socket_memory_test_fixture *fixture)
{
	unsigned int cpu;
	int sum = 0;

	for_each_possible_cpu(cpu)
		sum += *per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu);
	return sum;
}

/* clang-format on */

static noinline_for_stack void
socket_memory_test_schedule_reclaim(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 2);
	socket_memory_test_fixture_limits(fixture, 10, 20, 30);

	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_schedule(sk, 2 * PAGE_SIZE - 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE, sk->sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 2,
			socket_memory_test_fixture_percpu_sum(fixture));

	KUNIT_EXPECT_EQ(test, 1, __sk_mem_schedule(sk, PAGE_SIZE, SK_MEM_SEND));
	KUNIT_EXPECT_EQ(test, 3 * PAGE_SIZE, sk->sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 3,
			socket_memory_test_fixture_percpu_sum(fixture));

	__sk_mem_reclaim(sk, PAGE_SIZE + 17);
	KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE, sk->sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 2,
			socket_memory_test_fixture_percpu_sum(fixture));

	__sk_mem_reclaim(sk, 2 * PAGE_SIZE - 1);
	KUNIT_EXPECT_EQ(test, PAGE_SIZE, sk->sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 1,
			socket_memory_test_fixture_percpu_sum(fixture));

	__sk_mem_reclaim(sk, PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 0, sk->sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 6);
	socket_memory_test_fixture_limits(fixture, 5, 5, 5);
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_schedule(sk, 2 * PAGE_SIZE, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 0, sk->sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));
	KUNIT_EXPECT_EQ(test, 6, atomic_long_read(&fixture->allocated));
}

static noinline_for_stack void
socket_memory_test_limits_pressure(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 2);
	socket_memory_test_fixture_limits(fixture, 2, 3, 4);
	fixture->memory_pressure = 1;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 0, fixture->memory_pressure);

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 1;
	fixture->prot.enter_memory_pressure = socket_memory_test_enter_pressure;
	fixture->prot.leave_memory_pressure = socket_memory_test_leave_pressure;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&socket_memory_test_enter_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&socket_memory_test_leave_calls));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 4);
	fixture->memory_pressure = 1;
	fixture->prot.enter_memory_pressure = socket_memory_test_enter_pressure;
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_raise_allocated(sk, 0, 2, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&socket_memory_test_enter_calls));
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));
	KUNIT_EXPECT_EQ(test, 5, atomic_long_read(&fixture->allocated));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 1);
	socket_memory_test_fixture_limits(fixture, 2, 3, 4);
	fixture->memory_pressure = 1;
	__sk_mem_reduce_allocated(sk, 1);
	KUNIT_EXPECT_EQ(test, 0, fixture->memory_pressure);
	KUNIT_EXPECT_EQ(test, -1,
			socket_memory_test_fixture_percpu_sum(fixture));
}

static noinline_for_stack void
socket_memory_test_minimum_buffers(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 1;
	fixture->sysctl_rmem = PAGE_SIZE;
	fixture->sk.sk_type = SOCK_DGRAM;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 1;
	fixture->sysctl_wmem = PAGE_SIZE;
	fixture->sk.sk_type = SOCK_STREAM;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_SEND));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 1;
	fixture->sysctl_wmem = PAGE_SIZE;
	fixture->sk.sk_type = SOCK_DGRAM;
	refcount_set(&fixture->sk.sk_wmem_alloc, 1);
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_SEND));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 0;
	fixture->sysctl_rmem = 0;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->prot.memory_pressure = NULL;
	fixture->sysctl_rmem = 0;
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));
}

static noinline_for_stack void socket_memory_test_fairness(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 100);
	fixture->memory_pressure = 1;
	fixture->sysctl_rmem = 0;
	fixture->sk.sk_type = SOCK_DGRAM;
	atomic_set(&fixture->sk.sk_rmem_alloc, 5 * PAGE_SIZE);
	percpu_counter_set(&fixture->sockets_allocated, 1);
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 1,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 5);
	fixture->memory_pressure = 1;
	fixture->sysctl_rmem = 0;
	fixture->sk.sk_type = SOCK_DGRAM;
	atomic_set(&fixture->sk.sk_rmem_alloc, 5 * PAGE_SIZE);
	percpu_counter_set(&fixture->sockets_allocated, 1);
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 1;
	fixture->sysctl_rmem = 0;
	fixture->sk.sk_type = SOCK_DGRAM;
	atomic_set(&fixture->sk.sk_rmem_alloc, 5 * PAGE_SIZE);
	percpu_counter_set(&fixture->sockets_allocated, 2);
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));
}

static noinline_for_stack void
socket_memory_test_stream_force(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 4);
	fixture->memory_pressure = 1;
	fixture->sysctl_wmem = 0;
	fixture->sk.sk_type = SOCK_STREAM;
	fixture->sk.sk_sndbuf = 65536;
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_raise_allocated(sk, 1024, 1, SK_MEM_SEND));
	KUNIT_EXPECT_EQ(test, SOCK_MIN_SNDBUF, fixture->sk.sk_sndbuf);
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 4);
	fixture->memory_pressure = 1;
	fixture->sysctl_wmem = 0;
	fixture->sk.sk_type = SOCK_STREAM;
	fixture->sk.sk_wmem_queued = 65536;
	fixture->sk.sk_sndbuf = 131072;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 1024, 1, SK_MEM_SEND));
	KUNIT_EXPECT_EQ(test, 32768, fixture->sk.sk_sndbuf);
	KUNIT_EXPECT_EQ(test, 1,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 4);
	fixture->memory_pressure = 1;
	fixture->sysctl_wmem = 0;
	fixture->sk.sk_type = SOCK_STREAM;
	fixture->sk.sk_userlocks = SOCK_SNDBUF_LOCK;
	fixture->sk.sk_sndbuf = 4096;
	KUNIT_EXPECT_EQ(test, 0,
			__sk_mem_raise_allocated(sk, 1024, 1, SK_MEM_SEND));
	KUNIT_EXPECT_EQ(test, 4096, fixture->sk.sk_sndbuf);
}

static noinline_for_stack void
socket_memory_test_bypass_charge(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 10);
	socket_memory_test_fixture_limits(fixture, 3, 4, 4);
	fixture->memory_pressure = 1;
	fixture->sk.sk_bypass_prot_mem = true;
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 2, SK_MEM_SEND));
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	KUNIT_EXPECT_EQ(test, 1, __sk_mem_schedule(sk, PAGE_SIZE, SK_MEM_SEND));
	KUNIT_EXPECT_EQ(test, PAGE_SIZE, fixture->sk.sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	__sk_mem_reduce_allocated(sk, 2);
	KUNIT_EXPECT_EQ(test, 10, atomic_long_read(&fixture->allocated));
	KUNIT_EXPECT_EQ(test, 1, fixture->memory_pressure);
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	__sk_mem_reclaim(sk, PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 0, fixture->sk.sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 10, atomic_long_read(&fixture->allocated));
	KUNIT_EXPECT_EQ(test, 1, fixture->memory_pressure);

	socket_memory_test_fixture_reset(fixture);
	atomic_set(&fixture->sk.sk_rmem_alloc, PAGE_SIZE);
	__sk_charge(sk, GFP_KERNEL);
	KUNIT_EXPECT_EQ(test, 0, fixture->sk.sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, PAGE_SIZE,
			atomic_read(&fixture->sk.sk_rmem_alloc));
}

static noinline_for_stack void
socket_memory_test_accounting_transitions(struct kunit *test)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	atomic_long_set(&fixture->allocated, 2);
	socket_memory_test_fixture_limits(fixture, 3, 4, 5);
	fixture->memory_pressure = 1;
	__sk_mem_reduce_allocated(sk, 2);
	KUNIT_EXPECT_EQ(test, 0, fixture->memory_pressure);
	KUNIT_EXPECT_EQ(test, -2,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	socket_memory_test_fixture_limits(fixture, 3, 4, 5);
	fixture->sk.sk_forward_alloc = 4 * PAGE_SIZE;
	__sk_mem_reclaim(sk, 3 * PAGE_SIZE + 17);
	KUNIT_EXPECT_EQ(test, PAGE_SIZE, fixture->sk.sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, -3,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_clear_percpu(fixture);
	__sk_mem_reclaim(sk, PAGE_SIZE - 1);
	KUNIT_EXPECT_EQ(test, PAGE_SIZE, fixture->sk.sk_forward_alloc);
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 1);
	socket_memory_test_fixture_limits(fixture, 2, 3, 4);
	fixture->memory_pressure = 1;
	fixture->prot.enter_memory_pressure = socket_memory_test_enter_pressure;
	fixture->prot.leave_memory_pressure = socket_memory_test_leave_pressure;
	__sk_mem_reduce_allocated(sk, 1);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&socket_memory_test_leave_calls));
	KUNIT_EXPECT_EQ(test, 1, fixture->memory_pressure);
}

struct socket_memory_test_worker {
	struct completion done;
	atomic_t errors;
	struct sock sk;
	unsigned int round;
	int stage;
	int result;
};

struct socket_memory_test_workers {
	struct socket_memory_test_fixture *fixture;
	struct socket_memory_test_worker workers[SOCKET_MEMORY_TEST_WORKERS];
	struct task_struct *tasks[SOCKET_MEMORY_TEST_WORKERS];
};

static noinline_for_stack int
socket_memory_test_worker_round(struct socket_memory_test_worker *worker)
{
	int ret;

	ret = __sk_mem_schedule(&worker->sk, 2 * PAGE_SIZE, SK_MEM_RECV);
	if (ret != 1) {
		worker->stage = 1;
		worker->result = ret;
		return -EIO;
	}
	if (worker->sk.sk_forward_alloc != 2 * PAGE_SIZE) {
		worker->stage = 2;
		worker->result = worker->sk.sk_forward_alloc;
		return -EIO;
	}

	__sk_mem_reclaim(&worker->sk, 2 * PAGE_SIZE);
	if (worker->sk.sk_forward_alloc != 0) {
		worker->stage = 3;
		worker->result = worker->sk.sk_forward_alloc;
		return -EIO;
	}
	return 0;
}

static int socket_memory_test_worker(void *data)
{
	struct socket_memory_test_worker *worker = data;
	unsigned int round;

	for (round = 0; round < SOCKET_MEMORY_TEST_ROUNDS; round++) {
		if (socket_memory_test_worker_round(worker)) {
			atomic_inc(&worker->errors);
			worker->round = round;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static noinline_for_stack void socket_memory_test_concurrent(struct kunit *test)
{
	struct socket_memory_test_workers *workers;
	unsigned int index;
	bool timed_out = false;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	workers->fixture = socket_memory_test_fixture_new(test);
	KUNIT_ASSERT_NOT_NULL(test, workers->fixture);
	socket_memory_test_fixture_limits(workers->fixture, 1 << 20, 2 << 20,
					  4 << 20);
	workers->fixture->prot.memory_pressure = NULL;

	for (index = 0; index < SOCKET_MEMORY_TEST_WORKERS; index++) {
		struct socket_memory_test_worker *worker =
			&workers->workers[index];

		init_completion(&worker->done);
		atomic_set(&worker->errors, 0);
		worker->sk.sk_prot = &workers->fixture->prot;
		worker->sk.sk_type = SOCK_DGRAM;
		atomic_set(&worker->sk.sk_rmem_alloc, 0);
		refcount_set(&worker->sk.sk_wmem_alloc, 1);
		workers->tasks[index] = kthread_run(socket_memory_test_worker,
						    worker, "socket-memory-%u",
						    index);
		if (IS_ERR_OR_NULL(workers->tasks[index]))
			workers->tasks[index] = NULL;
		else
			get_task_struct(workers->tasks[index]);
	}

	for (index = 0; index < SOCKET_MEMORY_TEST_WORKERS; index++) {
		struct task_struct *task = workers->tasks[index];

		if (!task) {
			KUNIT_FAIL(test, "failed to launch worker %u", index);
			continue;
		}
		if (!wait_for_completion_timeout(&workers->workers[index].done,
						 SOCKET_MEMORY_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < SOCKET_MEMORY_TEST_WORKERS; index++) {
		struct socket_memory_test_worker *worker =
			&workers->workers[index];
		struct task_struct *task = workers->tasks[index];

		if (task)
			KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
		KUNIT_EXPECT_EQ_MSG(test, 0, atomic_read(&worker->errors),
				    "worker=%u round=%u stage=%d result=%d",
				    index, worker->round, worker->stage,
				    worker->result);
		KUNIT_EXPECT_EQ(test, 0,
				READ_ONCE(worker->sk.sk_forward_alloc));
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
	/* clang-format off */
	KUNIT_EXPECT_EQ(test, 0,
			socket_memory_test_fixture_percpu_sum(workers->fixture));
	/* clang-format on */
	KUNIT_EXPECT_EQ(test, 0,
			atomic_long_read(&workers->fixture->allocated));
}

#ifdef CONFIG_RUST_SOCKET_MEMORY_STATE

static void socket_memory_test_expect_count(struct kunit *test, u32 entry,
					    u32 entry_count, u32 progress_count,
					    u32 rollback_count,
					    u32 complete_count)
{
	static const u32 stages[] = {
		RUST_SOCKET_MEMORY_TEST_STAGE_ENTRY,
		RUST_SOCKET_MEMORY_TEST_STAGE_PROGRESS,
		RUST_SOCKET_MEMORY_TEST_STAGE_ROLLBACK,
		RUST_SOCKET_MEMORY_TEST_STAGE_COMPLETE,
	};
	const u32 expected[] = {
		entry_count,
		progress_count,
		rollback_count,
		complete_count,
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++)
		KUNIT_EXPECT_EQ(test, expected[index],
				rust_socket_memory_test_count(entry,
							      stages[index]));
}

static void socket_memory_test_expect_trace_slice(struct kunit *test, u32 start,
						  const u32 *expected,
						  size_t expected_count)
{
	u32 count = rust_socket_memory_test_trace_count();
	size_t index;

	KUNIT_EXPECT_EQ(test, start + expected_count, count);
	for (index = 0; index < expected_count && start + index < count;
	     index++) {
		/* clang-format off */
		KUNIT_EXPECT_EQ_MSG(test, expected[index],
				    rust_socket_memory_test_trace_at(start + index),
				    "trace[%zu]", start + index);
		/* clang-format on */
	}
}

static noinline_for_stack void
socket_memory_test_native_observe(struct kunit *test, u32 entry)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;
	socket_memory_state_test_reset_memcg();
	/* clang-format off */
	KUNIT_EXPECT_TRUE(test, entry >= RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE &&
			  entry <= RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE);
	/* clang-format on */

	switch (entry) {
	case RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE:
		KUNIT_EXPECT_EQ(test, 1,
				__sk_mem_raise_allocated(sk, 0, 1,
							 SK_MEM_RECV));
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_SCHEDULE:
		KUNIT_EXPECT_EQ(test, 1,
				__sk_mem_schedule(sk, PAGE_SIZE, SK_MEM_RECV));
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_REDUCE:
		__sk_mem_reduce_allocated(sk, 1);
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_RECLAIM:
		fixture->sk.sk_forward_alloc = PAGE_SIZE;
		__sk_mem_reclaim(sk, PAGE_SIZE);
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE:
		socket_memory_state_test_set_memcg(false, false, false);
		__sk_charge(sk, GFP_KERNEL);
		break;
	default:
		KUNIT_FAIL(test, "unknown entry %u", entry);
		break;
	}
}

static noinline_for_stack void
socket_memory_test_native_entries(struct kunit *test)
{
	u32 entry;

	socket_memory_state_test_reset_memcg();
	rust_socket_memory_test_scope(true);
	rust_socket_memory_test_reset();
	rust_socket_memory_test_capture(true);
	for (entry = RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE;
	     entry <= RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE; entry++)
		socket_memory_test_native_observe(test, entry);
	rust_socket_memory_test_capture(false);
	socket_memory_state_test_reset_memcg();

	/* clang-format off */
	socket_memory_test_expect_count(test,
					RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE,
					2, 2, 0, 2);
	socket_memory_test_expect_count(test,
					RUST_SOCKET_MEMORY_TEST_ENTRY_SCHEDULE,
					1, 1, 0, 1);
	socket_memory_test_expect_count(test,
					RUST_SOCKET_MEMORY_TEST_ENTRY_REDUCE,
					2, 2, 0, 2);
	socket_memory_test_expect_count(test,
					RUST_SOCKET_MEMORY_TEST_ENTRY_RECLAIM,
					1, 1, 0, 1);
	socket_memory_test_expect_count(test,
					RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE,
					1, 1, 0, 1);
	/* clang-format on */
	KUNIT_EXPECT_TRUE(test, rust_socket_memory_test_trace_count() > 0);
}

static noinline_for_stack void
socket_memory_test_native_failure_call(struct kunit *test, u32 entry, u32 stage)
{
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;
	unsigned int cpu;
	u32 expected;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;

	switch (entry) {
	case RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE:
		atomic_long_set(&fixture->allocated, 5);
		socket_memory_test_fixture_limits(fixture, 3, 4, 4);
		fixture->memory_pressure = 1;
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_SCHEDULE:
		fixture->sk.sk_forward_alloc = PAGE_SIZE;
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_REDUCE:
		atomic_long_set(&fixture->allocated, 2);
		fixture->memory_pressure = 1;
		cpu = get_cpu();
		*per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu) = 2;
		put_cpu();
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_RECLAIM:
		fixture->sk.sk_forward_alloc = 2 * PAGE_SIZE;
		cpu = get_cpu();
		*per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu) = 2;
		put_cpu();
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE:
		atomic_set(&fixture->sk.sk_rmem_alloc, PAGE_SIZE);
		socket_memory_state_test_set_memcg(false, false, false);
		break;
	default:
		KUNIT_FAIL(test, "unknown entry %u", entry);
		return;
	}

	socket_memory_state_test_reset_memcg();
	if (entry == RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE)
		socket_memory_state_test_set_memcg(false, false, false);
	rust_socket_memory_test_scope(true);
	rust_socket_memory_test_reset();
	rust_socket_memory_test_fail_next(entry, stage);
	rust_socket_memory_test_capture(true);

	switch (entry) {
	case RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE:
		KUNIT_EXPECT_EQ(test, 0,
				__sk_mem_raise_allocated(sk, 0, 1,
							 SK_MEM_RECV));
		KUNIT_EXPECT_EQ(test, 0,
				socket_memory_test_fixture_percpu_sum(fixture));
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_SCHEDULE:
		KUNIT_EXPECT_EQ(test, 0,
				__sk_mem_schedule(sk, PAGE_SIZE, SK_MEM_RECV));
		KUNIT_EXPECT_EQ(test, PAGE_SIZE, fixture->sk.sk_forward_alloc);
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_REDUCE:
		__sk_mem_reduce_allocated(sk, 1);
		KUNIT_EXPECT_EQ(test, 2,
				socket_memory_test_fixture_percpu_sum(fixture));
		KUNIT_EXPECT_EQ(test, 1, fixture->memory_pressure);
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_RECLAIM:
		__sk_mem_reclaim(sk, PAGE_SIZE);
		KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE,
				fixture->sk.sk_forward_alloc);
		KUNIT_EXPECT_EQ(test, 2,
				socket_memory_test_fixture_percpu_sum(fixture));
		break;
	case RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE:
		__sk_charge(sk, GFP_KERNEL);
		break;
	default:
		break;
	}

	rust_socket_memory_test_capture(false);
	expected = stage == RUST_SOCKET_MEMORY_TEST_STAGE_PROGRESS;
	socket_memory_test_expect_count(test, entry, 1, expected, 1, 0);
	KUNIT_EXPECT_EQ(test, 1U, rust_socket_memory_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, rust_socket_memory_test_trace_count());
	socket_memory_state_test_reset_memcg();
}

static noinline_for_stack void
socket_memory_test_native_failures(struct kunit *test)
{
	u32 entry;
	u32 stage;

	for (entry = RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE;
	     entry <= RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE; entry++)
		for (stage = RUST_SOCKET_MEMORY_TEST_STAGE_ENTRY;
		     stage <= RUST_SOCKET_MEMORY_TEST_STAGE_PROGRESS; stage++)
			socket_memory_test_native_failure_call(test, entry,
							       stage);
}

static noinline_for_stack void
socket_memory_test_native_order(struct kunit *test)
{
	static const u32 soft_trace[] = {
		RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS,
		RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_ADD,
		RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED,
		RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_SOFT,
		RUST_SOCKET_MEMORY_TEST_TRACE_LEAVE_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_POSITIVE,
	};
	static const u32 fairness_trace[] = {
		RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS,
		RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_ADD,
		RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED,
		RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_SOFT,
		RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_ENTER_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_HARD,
		RUST_SOCKET_MEMORY_TEST_TRACE_RMEM,
		RUST_SOCKET_MEMORY_TEST_TRACE_RMEM0,
		RUST_SOCKET_MEMORY_TEST_TRACE_HAS_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_GLOBAL_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_SOCKETS_ALLOCATED,
		RUST_SOCKET_MEMORY_TEST_TRACE_FAIR_LIMIT,
		RUST_SOCKET_MEMORY_TEST_TRACE_FAIR_STATE,
		RUST_SOCKET_MEMORY_TEST_TRACE_WMEM_QUEUED,
		RUST_SOCKET_MEMORY_TEST_TRACE_RMEM,
		RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ALLOC,
		RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_POSITIVE,
	};
	static const u32 force_trace[] = {
		RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS,
		RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_ADD,
		RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED,
		RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_GFP,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_CHARGE,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_REJECT,
		RUST_SOCKET_MEMORY_TEST_TRACE_SOCKET_TYPE,
		RUST_SOCKET_MEMORY_TEST_TRACE_MODERATE,
		RUST_SOCKET_MEMORY_TEST_TRACE_WMEM_QUEUED,
		RUST_SOCKET_MEMORY_TEST_TRACE_SNDBUF,
		RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_GFP,
		RUST_SOCKET_MEMORY_TEST_TRACE_FORCE_CHARGE,
		RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_POSITIVE,
	};
	static const u32 reduce_trace[] = {
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_UNCHARGE,
		RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS,
		RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_SUB,
		RUST_SOCKET_MEMORY_TEST_TRACE_GLOBAL_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED,
		RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_SOFT,
		RUST_SOCKET_MEMORY_TEST_TRACE_LEAVE_PRESSURE,
	};
	static const u32 reclaim_trace[] = {
		RUST_SOCKET_MEMORY_TEST_TRACE_RECLAIM_ROUND,
		RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ADD,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_UNCHARGE,
		RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS,
		RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_SUB,
		RUST_SOCKET_MEMORY_TEST_TRACE_GLOBAL_PRESSURE,
		RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED,
		RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_SOFT,
		RUST_SOCKET_MEMORY_TEST_TRACE_LEAVE_PRESSURE,
	};
	static const u32 charge_trace[] = {
		RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_NOFAIL,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_PRESENT,
		RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ALLOC,
		RUST_SOCKET_MEMORY_TEST_TRACE_RMEM,
		RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_CHARGE,
		RUST_SOCKET_MEMORY_TEST_TRACE_KMEM_CHARGE,
	};
	struct socket_memory_test_fixture *fixture =
		socket_memory_test_fixture_new(test);
	struct sock *sk;
	u32 start;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = &fixture->sk;
	socket_memory_state_test_reset_memcg();
	rust_socket_memory_test_scope(true);
	rust_socket_memory_test_reset();

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 2);
	socket_memory_test_fixture_limits(fixture, 2, 3, 4);
	fixture->memory_pressure = 1;
	start = rust_socket_memory_test_trace_count();
	rust_socket_memory_test_capture(true);
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	rust_socket_memory_test_capture(false);
	socket_memory_test_expect_trace_slice(test, start, soft_trace,
					      ARRAY_SIZE(soft_trace));
	KUNIT_EXPECT_EQ(test, 0, fixture->memory_pressure);

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 6);
	socket_memory_test_fixture_limits(fixture, 3, 4, 20);
	fixture->memory_pressure = 1;
	fixture->sysctl_rmem = 0;
	atomic_set(&fixture->sk.sk_rmem_alloc, 5 * PAGE_SIZE);
	percpu_counter_set(&fixture->sockets_allocated, 1);
	start = rust_socket_memory_test_trace_count();
	rust_socket_memory_test_capture(true);
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 0, 1, SK_MEM_RECV));
	rust_socket_memory_test_capture(false);
	socket_memory_test_expect_trace_slice(test, start, fairness_trace,
					      ARRAY_SIZE(fairness_trace));

	socket_memory_test_fixture_reset(fixture);
	socket_memory_state_test_reset_memcg();
	socket_memory_state_test_set_memcg(true, true, false);
	atomic_long_set(&fixture->allocated, 5);
	socket_memory_test_fixture_limits(fixture, 3, 4, 10);
	fixture->memory_pressure = 1;
	fixture->sysctl_wmem = 0;
	fixture->sk.sk_type = SOCK_STREAM;
	fixture->sk.sk_wmem_queued = 65536;
	fixture->sk.sk_sndbuf = 131072;
	start = rust_socket_memory_test_trace_count();
	rust_socket_memory_test_capture(true);
	KUNIT_EXPECT_EQ(test, 1,
			__sk_mem_raise_allocated(sk, 4096, 1, SK_MEM_SEND));
	rust_socket_memory_test_capture(false);
	socket_memory_test_expect_trace_slice(test, start, force_trace,
					      ARRAY_SIZE(force_trace));
	KUNIT_EXPECT_EQ(test, 1, socket_memory_state_test_force_charge_count());
	KUNIT_EXPECT_EQ(test, 1,
			socket_memory_test_fixture_percpu_sum(fixture));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 2);
	socket_memory_test_fixture_limits(fixture, 3, 4, 5);
	fixture->memory_pressure = 1;
	start = rust_socket_memory_test_trace_count();
	rust_socket_memory_test_capture(true);
	__sk_mem_reduce_allocated(sk, 1);
	rust_socket_memory_test_capture(false);
	socket_memory_test_expect_trace_slice(test, start, reduce_trace,
					      ARRAY_SIZE(reduce_trace));

	socket_memory_test_fixture_reset(fixture);
	atomic_long_set(&fixture->allocated, 2);
	socket_memory_test_fixture_limits(fixture, 3, 4, 5);
	fixture->memory_pressure = 1;
	fixture->sk.sk_forward_alloc = 2 * PAGE_SIZE;
	start = rust_socket_memory_test_trace_count();
	rust_socket_memory_test_capture(true);
	__sk_mem_reclaim(sk, PAGE_SIZE + 17);
	rust_socket_memory_test_capture(false);
	socket_memory_test_expect_trace_slice(test, start, reclaim_trace,
					      ARRAY_SIZE(reclaim_trace));

	socket_memory_test_fixture_reset(fixture);
	socket_memory_state_test_reset_memcg();
	socket_memory_state_test_set_memcg(true, true, true);
	atomic_set(&fixture->sk.sk_rmem_alloc, PAGE_SIZE);
	start = rust_socket_memory_test_trace_count();
	rust_socket_memory_test_capture(true);
	__sk_charge(sk, GFP_KERNEL);
	rust_socket_memory_test_capture(false);
	socket_memory_test_expect_trace_slice(test, start, charge_trace,
					      ARRAY_SIZE(charge_trace));
	KUNIT_EXPECT_EQ(test, 1, socket_memory_state_test_force_charge_count());

	socket_memory_state_test_reset_memcg();
	KUNIT_EXPECT_EQ(test, 0U, rust_socket_memory_test_failure_count());
}

#endif /* CONFIG_RUST_SOCKET_MEMORY_STATE */

static struct kunit_case socket_memory_test_cases[] = {
	KUNIT_CASE(socket_memory_test_schedule_reclaim),
	KUNIT_CASE(socket_memory_test_limits_pressure),
	KUNIT_CASE(socket_memory_test_minimum_buffers),
	KUNIT_CASE(socket_memory_test_fairness),
	KUNIT_CASE(socket_memory_test_stream_force),
	KUNIT_CASE(socket_memory_test_bypass_charge),
	KUNIT_CASE(socket_memory_test_accounting_transitions),
	KUNIT_CASE(socket_memory_test_concurrent),
#ifdef CONFIG_RUST_SOCKET_MEMORY_STATE
	KUNIT_CASE(socket_memory_test_native_entries),
	KUNIT_CASE(socket_memory_test_native_failures),
	KUNIT_CASE(socket_memory_test_native_order),
#endif
	{}
};

static struct kunit_suite socket_memory_test_suite = {
	.name = "socket_memory_state",
	.test_cases = socket_memory_test_cases,
};

kunit_test_suite(socket_memory_test_suite);
