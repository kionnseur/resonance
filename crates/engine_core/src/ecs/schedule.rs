use std::time::Duration;

use super::World;

pub type System = fn(&mut World, Duration);

#[derive(Debug, Default)]
pub struct Schedule {
    systems: Vec<System>,
}

impl Schedule {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_system(&mut self, system: System) {
        self.systems.push(system);
    }

    pub fn run(&self, world: &mut World, dt: Duration) {
        for system in &self.systems {
            system(world, dt);
        }
    }

    pub fn len(&self) -> usize {
        self.systems.len()
    }

    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }

    pub fn clear(&mut self) {
        self.systems.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq)]
    struct ExecutionLog(Vec<u32>);

    // ==========================
    // Test systems
    // ==========================

    fn first_system(world: &mut World, _dt: Duration) {
        for (_, log) in world.query_mut::<ExecutionLog>() {
            log.0.push(1);
        }
    }

    fn second_system(world: &mut World, _dt: Duration) {
        for (_, log) in world.query_mut::<ExecutionLog>() {
            log.0.push(2);
        }
    }

    // ==========================
    // Unit tests
    // ==========================

    #[test]
    fn schedule_runs_systems() {
        let mut world = World::new();
        let mut schedule = Schedule::new();

        let entity = world.spawn();

        world.insert(entity, 0i32);

        schedule.add_system(|world, _dt| {
            for (_, counter) in world.query_mut::<i32>() {
                *counter += 1;
            }
        });

        for _ in 0..5 {
            schedule.run(&mut world, Duration::from_secs(1));
        }

        assert_eq!(world.get::<i32>(entity), Some(&5));
    }

    #[test]
    fn schedule_runs_systems_in_order() {
        let mut world = World::new();
        let mut schedule = Schedule::new();

        let entity = world.spawn();

        world.insert(entity, ExecutionLog::default());

        schedule.add_system(first_system);
        schedule.add_system(second_system);

        schedule.run(&mut world, Duration::from_secs(1));

        assert_eq!(
            world.get::<ExecutionLog>(entity),
            Some(&ExecutionLog(vec![1, 2]))
        );
    }

    #[test]
    fn schedule_respects_reverse_order() {
        let mut world = World::new();
        let mut schedule = Schedule::new();

        let entity = world.spawn();

        world.insert(entity, ExecutionLog::default());

        schedule.add_system(second_system);
        schedule.add_system(first_system);

        schedule.run(&mut world, Duration::from_secs(1));

        assert_eq!(
            world.get::<ExecutionLog>(entity),
            Some(&ExecutionLog(vec![2, 1]))
        );
    }
}
