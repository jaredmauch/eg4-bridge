use crate::prelude::*;

use eg4::{
    inverter::WaitForReply,
    packet::{DeviceFunction, TranslatedData},
};
use jiff::{civil::DateTime, tz::TimeZone, SignedDuration, ZonedDateTime};

/// TimeSync handles the synchronization of time between the system and the EG4 inverter.
/// This is important for accurate logging and scheduling of operations.
pub struct TimeSync {
    channels: Channels,
    inverter: config::Inverter,
}

impl TimeSync {
    /// Creates a new TimeSync instance for a specific inverter
    /// 
    /// # Arguments
    /// * `channels` - Communication channels for sending/receiving packets
    /// * `inverter` - The inverter configuration to sync time with
    pub fn new(channels: Channels, inverter: config::Inverter) -> Self {
        Self { channels, inverter }
    }

    /// Executes the time synchronization process
    /// 
    /// This function:
    /// 1. Checks if time sync is allowed (not in read-only mode)
    /// 2. Reads the current time from the inverter
    /// 3. Compares it with the system time
    /// 4. Updates the inverter's time if the difference is significant
    /// 
    /// # Returns
    /// * `Result<()>` - Ok if successful, error if any step fails
    pub async fn run(&self) -> Result<()> {
        // Create a packet to read the current time from register 12
        // Register 12 contains the inverter's current time in BCD format
        let packet = Packet::TranslatedData(TranslatedData {
            datalog: self.inverter.datalog().expect("datalog must be set for timesync command"),
            device_function: DeviceFunction::ReadHold,
            inverter: self.inverter.serial().expect("serial must be set for timesync command"),
            register: 12,
            values: vec![3, 0],  // Read 3 registers (6 bytes) starting at offset 0
        });

        let mut receiver = self.channels.from_inverter.subscribe();

        // Send the read request to the inverter
        if let Err(e) = self.channels.to_coordinator.send(crate::coordinator::ChannelData::SendPacket(packet.clone())) {
            bail!("Failed to send packet to coordinator: {}", e);
        }

        // Wait for and process the inverter's response
        if let Packet::TranslatedData(td) = receiver.wait_for_reply(&packet).await? {
            // Extract time components from the response
            // Values are in BCD format: [year, month, day, hour, minute, second]
            // Inverter clock is wall/local time; years are since 2000.
            let inverter_local = DateTime::new(
                2000 + td.values[0] as i16,
                td.values[1] as i8,
                td.values[2] as i8,
                td.values[3] as i8,
                td.values[4] as i8,
                td.values[5] as i8,
                0,
            )
            .map_err(|e| anyhow!("invalid inverter datetime: {e}"))?;

            let now = ZonedDateTime::now();
            let inverter_zdt = inverter_local
                .to_zoned_datetime(TimeZone::system())
                .map_err(|e| anyhow!("invalid inverter zoned datetime: {e}"))?;

            // inverter - system (positive means inverter is ahead)
            let time_diff = inverter_zdt.timestamp() - now.timestamp();
            info!(
                "Time sync for inverter {}: {}",
                self.inverter.datalog().map(|s| s.to_string()).unwrap_or_default(),
                time_diff
            );

            // Define thresholds for time synchronization
            // Maximum allowed time difference (10 minutes) - prevents large jumps
            let max_limit = SignedDuration::from_secs(600);
            // Minimum time difference to trigger update (30 seconds) - prevents unnecessary updates
            let min_limit = SignedDuration::from_secs(30);

            // Skip time sync if inverter is in read-only mode to prevent accidental changes
            if self.inverter.read_only() {
                info!("Skipping time sync for inverter {} (read-only mode)",
                    self.inverter.datalog().map(|s| s.to_string()).unwrap_or_default());
                return Ok(());
            }

            // Only update if time difference is significant but not too large
            // This prevents both unnecessary updates and dangerous large time jumps
            if (time_diff > min_limit && time_diff <= max_limit) || 
               (time_diff < -min_limit && time_diff >= -max_limit) {
                // Create and send the time update packet
                let packet = self.set_time_packet(now);

                if let Err(e) = self.channels.to_coordinator.send(crate::coordinator::ChannelData::SendPacket(packet.clone())) {
                    bail!("Failed to send packet to coordinator: {}", e);
                }

                // Wait for confirmation of the time update
                if let Packet::TranslatedData(_) = receiver.wait_for_reply(&packet).await? {
                    debug!("time set ok");
                } else {
                    warn!("time set didn't get confirmation reply!");
                }
            } else if time_diff.abs() > max_limit {
                // Log a warning if the time difference is too large
                // This might indicate a problem that needs manual intervention
                warn!(
                    "Time difference of {} exceeds maximum allowed adjustment of 10 minutes. Manual intervention may be required.",
                    time_diff
                );
            }
        }

        Ok(())
    }

    /// Creates a packet to set the inverter's time
    /// 
    /// # Arguments
    /// * `now` - The current system time in the local timezone
    /// 
    /// # Returns
    /// * `Packet` - A packet containing the new time values
    fn set_time_packet(&self, now: ZonedDateTime) -> Packet {
        Packet::TranslatedData(TranslatedData {
            datalog: self.inverter.datalog().expect("datalog must be set for timesync command"),
            device_function: DeviceFunction::WriteMulti,
            inverter: self.inverter.serial().expect("serial must be set for timesync command"),
            register: 12,
            values: vec![
                (now.year() - 2000) as u8,  // Convert year to years since 2000
                now.month() as u8,
                now.day() as u8,
                now.hour() as u8,
                now.minute() as u8,
                now.second() as u8,
            ],
        })
    }
}
